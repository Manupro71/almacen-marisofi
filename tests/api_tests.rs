use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use marisofi_inventario::app::build_router;
use marisofi_inventario::auth::build_auth_config;
use marisofi_inventario::db::{init_db, AppState};
use serde_json::{json, Value};
use std::path::PathBuf;
use tower::ServiceExt;

async fn setup_test_app(
    admin_password: Option<String>,
    wompi_events_secret: Option<String>,
) -> (axum::Router, marisofi_inventario::db::DbBackend, PathBuf) {
    let tmp_dir = std::env::temp_dir().join(format!("marisofi_test_{}", uuid::Uuid::new_v4()));
    let db_path = tmp_dir.join("test.db");
    let uploads_dir = tmp_dir.join("uploads");
    let backups_dir = tmp_dir.join("backups");
    let static_dir = PathBuf::from("static");

    let (db, is_remote) = init_db(&db_path, None, None).await.expect("init_db failed");
    let state = AppState {
        db: db.clone(),
        is_remote,
        db_path,
        uploads_dir,
        backups_dir,
        auth: build_auth_config("marisofi".to_string(), admin_password),
        wompi_private_key: None,
        wompi_events_secret,
    };

    (build_router(state, static_dir), db, tmp_dir)
}

async fn body_to_json(body: Body) -> Value {
    let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn flujo_completo_vestuarios_y_factura_electronica() {
    let (app, _db, tmp_dir) = setup_test_app(None, None).await;

    // 1. Crear vestuario
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/vestuarios")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "nombre": "Traje Folclor Cumbia Rojo",
                        "categoria": "Folclor",
                        "talla": "M",
                        "color": "Rojo y Blanco",
                        "precio_alquiler": 45000.0,
                        "deposito": 20000.0,
                        "stock_total": 5,
                        "descripcion": "Falda amplia con blusa bordada"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let vestuario = body_to_json(res.into_body()).await;
    let vid = vestuario["id"].as_i64().unwrap();
    assert_eq!(vestuario["stock_disponible"], 5);

    // 2. Ajuste rápido de precio y stock (+2 unidades y nuevo precio 50000)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/vestuarios/{}/ajuste", vid))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "delta_stock": 2,
                        "nuevo_precio": 50000.0
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let actualizado = body_to_json(res.into_body()).await;
    assert_eq!(actualizado["stock_total"], 7);
    assert_eq!(actualizado["stock_disponible"], 7);
    assert_eq!(actualizado["precio_alquiler"], 50000.0);

    // 3. Emitir factura electrónica para alquiler de 3 unidades (con idempotency_key)
    let idem_payload = json!({
        "cliente_nombre": "Camila Torres",
        "cliente_telefono": "3001234567",
        "fecha_alquiler": "2026-12-05",
        "fecha_devolucion": "2026-12-10",
        "idempotency_key": "test-idem-001",
        "items": [
            { "vestuario_id": vid, "cantidad": 3 }
        ]
    })
    .to_string();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/facturas")
                .header("content-type", "application/json")
                .body(Body::from(idem_payload.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let factura = body_to_json(res.into_body()).await;
    let fid = factura["id"].as_i64().unwrap();
    assert_eq!(factura["nombre_almacen"], "Almacén Marisofi");
    assert_eq!(factura["fecha_alquiler"], "2026-12-05");
    assert_eq!(factura["fecha_devolucion"], "2026-12-10");
    assert_eq!(factura["total"], 150000.0);
    assert_eq!(factura["items"][0]["cantidad"], 3);

    // 3b. Reenvío duplicado con la misma idempotency_key NO debe crear otra factura ni descontar stock
    let res_dup = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/facturas")
                .header("content-type", "application/json")
                .body(Body::from(idem_payload))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_dup.status(), StatusCode::OK);
    let factura_dup = body_to_json(res_dup.into_body()).await;
    assert_eq!(factura_dup["id"].as_i64().unwrap(), fid);

    // 4. Verificar descuento automático de stock disponible (7 - 3 = 4)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/vestuarios/{}", vid))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let v_after = body_to_json(res.into_body()).await;
    assert_eq!(v_after["stock_disponible"], 4);

    // 5. Intentar alquilar más de lo disponible (5 > 4) debe fallar con 409
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/facturas")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "cliente_nombre": "Otro Cliente",
                        "fecha_alquiler": "2026-12-05",
                        "fecha_devolucion": "2026-12-08",
                        "items": [
                            { "vestuario_id": vid, "cantidad": 5 }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);

    // 6. Verificar factura HTML contiene Almacén Marisofi, fechas y prendas
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/facturas/{}/html", fid))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html_bytes = axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let html = String::from_utf8(html_bytes.to_vec()).unwrap();
    assert!(html.contains("Almacén Marisofi"));
    assert!(html.contains("2026-12-05"));
    assert!(html.contains("2026-12-10"));
    assert!(html.contains("Traje Folclor Cumbia Rojo"));

    // 7. No debe permitir eliminar mientras el alquiler esté activo
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/vestuarios/{}", vid))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);

    // 8. Marcar factura como devuelta -> debe reponer stock a 7
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/facturas/{}/devolver", fid))
                .header("content-type", "application/json")
                .body(Body::from(json!({ "notas_devolucion": "Devuelto completo" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let devuelta = body_to_json(res.into_body()).await;
    assert_eq!(devuelta["estado"], "DEVUELTO");

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/vestuarios/{}", vid))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let v_restored = body_to_json(res.into_body()).await;
    assert_eq!(v_restored["stock_disponible"], 7);

    // 9. Ahora sí permite eliminar el vestuario, manteniendo intacta la factura histórica
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/vestuarios/{}", vid))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/facturas/{}", fid))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let f_hist = body_to_json(res.into_body()).await;
    assert_eq!(f_hist["items"][0]["nombre_vestuario"], "Traje Folclor Cumbia Rojo");

    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[tokio::test]
async fn webhook_wompi_marca_factura_como_pagada() {
    use marisofi_inventario::db::DbVal;
    use sha2::{Digest, Sha256};

    let events_secret = "test_events_secret_marisofi";
    let (app, db, tmp_dir) = setup_test_app(
        Some("clave123".to_string()),
        Some(events_secret.to_string()),
    )
    .await;

    // Sembrar vestuario y factura con wompi_link_id directamente en BD para simular pago Wompi
    db.execute(
        "INSERT INTO facturas (
            numero_factura, codigo_verificacion, nombre_almacen, cliente_nombre,
            fecha_alquiler, fecha_devolucion, estado, subtotal, total, creado_en,
            link_pago, wompi_link_id, pago_estado
         ) VALUES ('FAC-2026-0099', 'ABC123DEF456', 'Almacén Marisofi', 'Laura Ruiz',
                   '2026-12-05', '2026-12-09', 'ACTIVO', 80000.0, 80000.0, '2026-12-05 20:00:00',
                   'https://checkout.wompi.co/l/pl_test_xyz999', 'pl_test_xyz999', 'PENDIENTE')",
        vec![],
    )
    .await
    .unwrap();

    // 1. Webhook con firma inválida debe ser rechazado con 401
    let bad_event = json!({
        "event": "transaction.updated",
        "data": {
            "transaction": {
                "id": "tx-fake-1",
                "status": "APPROVED",
                "amount_in_cents": 8000000,
                "payment_method_type": "NEQUI",
                "payment_link_id": "pl_test_xyz999"
            }
        },
        "signature": {
            "properties": ["transaction.id", "transaction.status", "transaction.amount_in_cents"],
            "checksum": "FIRMA_INVALIDA"
        },
        "timestamp": 1733450000
    });

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/webhooks/wompi")
                .header("content-type", "application/json")
                .body(Body::from(bad_event.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    // 2. Webhook con firma SHA-256 válida (sin cookie de sesión, como lo envía Wompi)
    let ts: i64 = 1733450123;
    let raw_to_hash = format!("tx-real-777APPROVED8000000{}{}", ts, events_secret);
    let mut hasher = Sha256::new();
    hasher.update(raw_to_hash.as_bytes());
    let valid_checksum = format!("{:X}", hasher.finalize());

    let valid_event = json!({
        "event": "transaction.updated",
        "data": {
            "transaction": {
                "id": "tx-real-777",
                "status": "APPROVED",
                "amount_in_cents": 8000000,
                "payment_method_type": "NEQUI",
                "payment_link_id": "pl_test_xyz999"
            }
        },
        "signature": {
            "properties": ["transaction.id", "transaction.status", "transaction.amount_in_cents"],
            "checksum": valid_checksum
        },
        "timestamp": ts
    });

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/webhooks/wompi")
                .header("content-type", "application/json")
                .header("x-event-checksum", &valid_checksum)
                .body(Body::from(valid_event.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = body_to_json(res.into_body()).await;
    assert_eq!(body["updated"], 1);

    // Verificar en BD que quedó PAGADO con método NEQUI y referencia tx-real-777
    let row = db
        .query_opt(
            "SELECT pago_estado, pago_metodo, pago_referencia FROM facturas WHERE wompi_link_id = ?1",
            vec![DbVal::Text("pl_test_xyz999".to_string())],
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.string(0).unwrap(), "PAGADO");
    assert_eq!(row.string(1).unwrap(), "NEQUI");
    assert_eq!(row.string(2).unwrap(), "tx-real-777");

    let _ = std::fs::remove_dir_all(tmp_dir);
}
