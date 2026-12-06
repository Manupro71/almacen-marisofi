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

async fn setup_test_app(admin_password: Option<String>) -> (axum::Router, PathBuf) {
    let tmp_dir = std::env::temp_dir().join(format!("marisofi_test_{}", uuid::Uuid::new_v4()));
    let db_path = tmp_dir.join("test.db");
    let uploads_dir = tmp_dir.join("uploads");
    let backups_dir = tmp_dir.join("backups");
    let static_dir = PathBuf::from("static");

    let (db, is_remote) = init_db(&db_path, None, None).await.expect("init_db failed");
    let state = AppState {
        db,
        is_remote,
        db_path,
        uploads_dir,
        backups_dir,
        auth: build_auth_config("marisofi".to_string(), admin_password),
        wompi_private_key: None,
    };

    (build_router(state, static_dir), tmp_dir)
}

async fn body_to_json(body: Body) -> Value {
    let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn flujo_completo_vestuarios_y_factura_electronica() {
    let (app, tmp_dir) = setup_test_app(None).await;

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
