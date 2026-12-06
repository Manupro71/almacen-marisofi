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

async fn setup_test_app_ext(
    admin_password: Option<String>,
    wompi_events_secret: Option<String>,
    alegra_email: Option<String>,
    alegra_token: Option<String>,
    alegra_base_url: Option<String>,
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
        alegra_email,
        alegra_token,
        alegra_base_url,
    };

    (build_router(state, static_dir), db, tmp_dir)
}

async fn setup_test_app(
    admin_password: Option<String>,
    wompi_events_secret: Option<String>,
) -> (axum::Router, marisofi_inventario::db::DbBackend, PathBuf) {
    setup_test_app_ext(admin_password, wompi_events_secret, None, None, None).await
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

#[tokio::test]
async fn portal_publico_y_aprobacion_solicitud_con_auth_activa() {
    let (app, _db, tmp_dir) = setup_test_app(Some("secreta2026".to_string()), None).await;

    // 1. Iniciar sesión como admin para sembrar un vestuario
    let res_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "username": "marisofi", "password": "secreta2026" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_login.status(), StatusCode::OK);
    let cookie = res_login
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();

    let res_v = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/vestuarios")
                .header("content-type", "application/json")
                .header("cookie", &cookie)
                .body(Body::from(
                    json!({
                        "nombre": "Vestido Salsa Dorado",
                        "categoria": "Salsa",
                        "talla": "S",
                        "color": "Dorado",
                        "precio_alquiler": 60000.0,
                        "deposito": 30000.0,
                        "stock_total": 3,
                        "descripcion": "Con flecos y tocado"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_v.status(), StatusCode::CREATED);
    let v = body_to_json(res_v.into_body()).await;
    let vid = v["id"].as_i64().unwrap();

    // 2. Sin cookie de sesión: el panel admin /api/vestuarios está protegido (401),
    //    pero /catalogo y /api/public/catalogo funcionan libremente para clientes.
    let res_priv = app
        .clone()
        .oneshot(Request::builder().uri("/api/vestuarios").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res_priv.status(), StatusCode::UNAUTHORIZED);

    let res_pub = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/public/catalogo")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_pub.status(), StatusCode::OK);
    let cat = body_to_json(res_pub.into_body()).await;
    assert_eq!(cat["catalogo_activo"], true);
    assert_eq!(cat["vestuarios"].as_array().unwrap().len(), 1);
    assert_eq!(cat["vestuarios"][0]["disponible"], true);

    // 3. Cliente envía solicitud pública por 2 unidades (sin login)
    let res_sol = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/public/solicitudes")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "cliente_nombre": "Sofía Herrera",
                        "cliente_telefono": "3105551234",
                        "cliente_documento": "1020304050",
                        "cliente_email": "sofia@ejemplo.com",
                        "fecha_evento": "2026-12-15",
                        "fecha_devolucion": "2026-12-18",
                        "notas": "Presentación de salsa",
                        "items": [{ "vestuario_id": vid, "cantidad": 2 }]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_sol.status(), StatusCode::CREATED);
    let sol = body_to_json(res_sol.into_body()).await;
    let sol_id = sol["id"].as_i64().unwrap();
    let codigo_sol = sol["codigo_solicitud"].as_str().unwrap().to_string();
    assert_eq!(sol["estado"], "PENDIENTE");
    assert_eq!(sol["subtotal_estimado"], 120000.0);

    // 4. Stock NO debe haberse descontado todavía (sigue en 3)
    let res_check = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/vestuarios/{}", vid))
                .header("cookie", &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let v_before = body_to_json(res_check.into_body()).await;
    assert_eq!(v_before["stock_disponible"], 3);

    // 5. Admin aprueba la solicitud en 1 clic -> crea Factura y descuenta stock a 1
    let res_approve = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/solicitudes/{}/aprobar", sol_id))
                .header("content-type", "application/json")
                .header("cookie", &cookie)
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_approve.status(), StatusCode::OK);
    let approved = body_to_json(res_approve.into_body()).await;
    assert_eq!(approved["solicitud"]["estado"], "APROBADA");
    assert_eq!(approved["factura"]["total"], 120000.0);
    assert_eq!(approved["factura"]["cliente_email"], "sofia@ejemplo.com");

    // Verificar stock descontado (3 - 2 = 1)
    let res_after = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/vestuarios/{}", vid))
                .header("cookie", &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let v_after = body_to_json(res_after.into_body()).await;
    assert_eq!(v_after["stock_disponible"], 1);

    // 6. Cliente consulta estado de su solicitud por código público -> APROBADA
    let res_track = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/public/solicitudes/{}", codigo_sol))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_track.status(), StatusCode::OK);
    let tracked = body_to_json(res_track.into_body()).await;
    assert_eq!(tracked["estado"], "APROBADA");

    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[tokio::test]
async fn facturacion_electronica_alegra_dian_e2e() {
    use axum::{routing::{get, post}, Json, Router};

    // Servidor simulado de Alegra API v1 en puerto efímero local
    let mock_alegra = Router::new()
        .route(
            "/company",
            get(|| async {
                Json(json!({
                    "name": "Almacén Marisofi SAS",
                    "identification": "900123456-1",
                    "regime": "SIMPLIFIED_REGIME"
                }))
            }),
        )
        .route(
            "/number-templates",
            get(|| async {
                Json(json!([
                    {
                        "id": "12",
                        "name": "Factura Electrónica DIAN",
                        "prefix": "FEV",
                        "documentType": "invoice",
                        "isElectronic": true,
                        "status": "active"
                    }
                ]))
            }),
        )
        .route(
            "/taxes",
            get(|| async {
                Json(json!([
                    { "id": "3", "name": "IVA", "percentage": "19.00", "status": "active" }
                ]))
            }),
        )
        .route(
            "/items",
            get(|| async {
                Json(json!([
                    { "id": "77", "name": "Alquiler de Vestuario" }
                ]))
            }),
        )
        .route(
            "/contacts",
            get(|| async { Json(json!([])) }).post(|Json(body): Json<Value>| async move {
                assert_eq!(body["identificationObject"]["type"], "CC");
                assert_eq!(body["identificationObject"]["number"], "1098765432");
                Json(json!({ "id": "501", "name": body["name"] }))
            }),
        )
        .route(
            "/invoices",
            post(|Json(body): Json<Value>| async move {
                assert_eq!(body["stamp"]["generateStamp"], true);
                assert_eq!(body["paymentForm"], "CASH");
                assert_eq!(body["paymentMethod"], "transfer");
                Json(json!({
                    "id": "9901",
                    "status": "open",
                    "numberTemplate": { "fullNumber": "FEV-1050" },
                    "stamp": {
                        "cufe": "cufe_dian_prueba_9901_abc123",
                        "legalStatus": "ACCEPTED"
                    }
                }))
            }),
        )
        .route(
            "/invoices/9901",
            get(|| async {
                Json(json!({
                    "id": "9901",
                    "status": "open",
                    "numberTemplate": { "fullNumber": "FEV-1050" },
                    "stamp": {
                        "cufe": "cufe_dian_prueba_9901_abc123",
                        "legalStatus": "ACCEPTED"
                    },
                    "pdf": "https://cdn.alegra.com/pdf/FEV-1050.pdf",
                    "xml": "https://cdn.alegra.com/xml/FEV-1050.xml"
                }))
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, mock_alegra).await;
    });

    let base_url = format!("http://{}", addr);
    let (app, _db, tmp_dir) = setup_test_app_ext(
        None,
        None,
        Some("ventas@marisofi.com".to_string()),
        Some("token_secreto_alegra".to_string()),
        Some(base_url),
    )
    .await;

    // 1. Probar diagnóstico de conexión Alegra
    let res_diag = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/alegra/probar")
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_diag.status(), StatusCode::OK);
    let diag = body_to_json(res_diag.into_body()).await;
    assert_eq!(diag["conectado"], true);
    assert_eq!(diag["empresa_nombre"], "Almacén Marisofi SAS");
    assert_eq!(diag["plantillas"][0]["prefix"], "FEV");

    // 2. Crear vestuario y factura local
    let res_v = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/vestuarios")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "nombre": "Traje Gala Esmeralda",
                        "categoria": "Gala",
                        "talla": "M",
                        "precio_alquiler": 90000.0,
                        "stock_total": 2
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let vid = body_to_json(res_v.into_body()).await["id"].as_i64().unwrap();

    let res_f = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/facturas")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "cliente_nombre": "Andrés Mejía",
                        "cliente_telefono": "3120001122",
                        "cliente_tipo_doc": "CC",
                        "cliente_documento": "1098765432",
                        "cliente_email": "andres@correo.com",
                        "fecha_alquiler": "2026-12-06",
                        "fecha_devolucion": "2026-12-09",
                        "items": [{ "vestuario_id": vid, "cantidad": 1 }]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_f.status(), StatusCode::CREATED);
    let fid = body_to_json(res_f.into_body()).await["id"].as_i64().unwrap();

    // 3. Emitir factura electrónica DIAN en Alegra
    let res_al = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/facturas/{}/alegra", fid))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "forma_pago": "CASH",
                        "metodo_pago": "transfer",
                        "timbrar_dian": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_al.status(), StatusCode::OK);
    let fac_dian = body_to_json(res_al.into_body()).await;
    assert_eq!(fac_dian["alegra_id"], "9901");
    assert_eq!(fac_dian["alegra_numero"], "FEV-1050");
    assert_eq!(fac_dian["alegra_estado"], "EMITIDA_DIAN");
    assert_eq!(fac_dian["alegra_cufe"], "cufe_dian_prueba_9901_abc123");
    assert_eq!(
        fac_dian["alegra_pdf_url"],
        "https://cdn.alegra.com/pdf/FEV-1050.pdf"
    );

    // 4. Intentar emitir nuevamente la misma factura debe responder 409 Conflict (anti-doble facturación DIAN)
    let res_dup = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/facturas/{}/alegra", fid))
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_dup.status(), StatusCode::CONFLICT);

    // 5. Verificar que la vista HTML imprimible incluya el número DIAN y CUFE
    let res_html = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/facturas/{}/html", fid))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let html = String::from_utf8(
        axum::body::to_bytes(res_html.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(html.contains("FEV-1050"));
    assert!(html.contains("cufe_dian_prueba_9901_abc123"));

    // 6. Sincronizar estado DIAN funciona correctamente
    let res_sync = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/facturas/{}/alegra/sincronizar", fid))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_sync.status(), StatusCode::OK);

    let _ = std::fs::remove_dir_all(tmp_dir);
}
