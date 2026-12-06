use crate::alegra::{AlegraClient, AlegraEmitOptions};
use crate::db::{
    get_alegra_credentials, get_configuracion_state, AppState, DbBackend, DbVal,
};
use crate::error::AppError;
use crate::models::{
    ActualizarPagoRequest, CrearFactura, DevolverFacturaRequest, EmitirAlegraRequest, Factura,
    FacturaItem, FiltroFacturas,
};
use crate::pagos;
use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse},
    Json,
};
use chrono::{Local, NaiveDate};
use serde_json::{json, Value};
use uuid::Uuid;

fn hoy_iso() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

pub async fn cargar_factura_por_id(db: &DbBackend, id: i64) -> Result<Factura, AppError> {
    let hoy = hoy_iso();
    let row = db
        .query_opt(
            "SELECT id, numero_factura, codigo_verificacion, nombre_almacen, nit_almacen,
                    telefono_almacen, direccion_almacen, cliente_nombre, cliente_telefono,
                    cliente_documento, fecha_alquiler, fecha_devolucion, fecha_devuelto_real,
                    estado, subtotal, descuento, deposito_total, total, notas, creado_en,
                    link_pago, pago_estado, wompi_link_id, pago_metodo, pago_referencia, pago_fecha,
                    cliente_tipo_doc, cliente_email, alegra_id, alegra_numero, alegra_cufe,
                    alegra_estado, alegra_pdf_url, alegra_xml_url, alegra_error, alegra_emitida_en
             FROM facturas WHERE id = ?1",
            vec![DbVal::Int(id)],
        )
        .await?
        .ok_or_else(|| AppError::NotFound("Factura no encontrada".to_string()))?;

    let estado = row.string(13)?;
    let fecha_devolucion = row.string(11)?;
    let esta_vencida = estado == "ACTIVO" && fecha_devolucion < hoy;

    let mut factura = Factura {
        id: row.i64(0)?,
        numero_factura: row.string(1)?,
        codigo_verificacion: row.string(2)?,
        nombre_almacen: row.string(3)?,
        nit_almacen: row.string(4)?,
        telefono_almacen: row.string(5)?,
        direccion_almacen: row.string(6)?,
        cliente_nombre: row.string(7)?,
        cliente_telefono: row.string(8)?,
        cliente_documento: row.string(9)?,
        cliente_tipo_doc: row.string(26)?,
        cliente_email: row.string(27)?,
        fecha_alquiler: row.string(10)?,
        fecha_devolucion,
        fecha_devuelto_real: row.opt_string(12)?,
        estado,
        esta_vencida,
        subtotal: row.f64(14)?,
        descuento: row.f64(15)?,
        deposito_total: row.f64(16)?,
        total: row.f64(17)?,
        notas: row.string(18)?,
        creado_en: row.string(19)?,
        link_pago: row.string(20)?,
        pago_estado: row.string(21)?,
        wompi_link_id: row.string(22)?,
        pago_metodo: row.string(23)?,
        pago_referencia: row.string(24)?,
        pago_fecha: row.opt_string(25)?,
        alegra_id: row.string(28)?,
        alegra_numero: row.string(29)?,
        alegra_cufe: row.string(30)?,
        alegra_estado: row.string(31)?,
        alegra_pdf_url: row.string(32)?,
        alegra_xml_url: row.string(33)?,
        alegra_error: row.string(34)?,
        alegra_emitida_en: row.opt_string(35)?,
        items: Vec::new(),
    };

    let item_rows = db
        .query_all(
            "SELECT id, factura_id, vestuario_id, codigo_vestuario, nombre_vestuario,
                    talla, categoria, cantidad, precio_unitario, subtotal
             FROM factura_items WHERE factura_id = ?1 ORDER BY id ASC",
            vec![DbVal::Int(id)],
        )
        .await?;

    for r in &item_rows {
        factura.items.push(FacturaItem {
            id: r.i64(0)?,
            factura_id: r.i64(1)?,
            vestuario_id: r.opt_i64(2)?,
            codigo_vestuario: r.string(3)?,
            nombre_vestuario: r.string(4)?,
            talla: r.string(5)?,
            categoria: r.string(6)?,
            cantidad: r.i64(7)?,
            precio_unitario: r.f64(8)?,
            subtotal: r.f64(9)?,
        });
    }

    Ok(factura)
}

pub async fn listar_facturas(
    State(state): State<AppState>,
    Query(filtro): Query<FiltroFacturas>,
) -> Result<Json<Vec<Factura>>, AppError> {
    let hoy = hoy_iso();
    let mut sql = String::from("SELECT id FROM facturas WHERE 1=1");
    let mut values: Vec<DbVal> = Vec::new();
    let mut idx = 1;

    if let Some(q) = filtro.q.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let pattern = format!("%{}%", q);
        sql.push_str(&format!(
            " AND (numero_factura LIKE ?{} OR cliente_nombre LIKE ?{} OR cliente_telefono LIKE ?{} OR cliente_documento LIKE ?{}
                   OR EXISTS (SELECT 1 FROM factura_items fi WHERE fi.factura_id = facturas.id AND fi.nombre_vestuario LIKE ?{}))",
            idx, idx + 1, idx + 2, idx + 3, idx + 4
        ));
        for _ in 0..5 {
            values.push(DbVal::Text(pattern.clone()));
        }
        idx += 5;
    }

    if let Some(estado) = filtro
        .estado
        .as_ref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "TODOS")
    {
        if estado == "VENCIDO" {
            sql.push_str(&format!(" AND estado = 'ACTIVO' AND fecha_devolucion < ?{}", idx));
            values.push(DbVal::Text(hoy));
        } else {
            sql.push_str(&format!(" AND estado = ?{}", idx));
            values.push(DbVal::Text(estado.to_string()));
        }
    }

    sql.push_str(" ORDER BY id DESC");

    let rows = state.db.query_all(&sql, values).await?;
    let mut facturas = Vec::with_capacity(rows.len());
    for r in &rows {
        let id = r.i64(0)?;
        facturas.push(cargar_factura_por_id(&state.db, id).await?);
    }

    Ok(Json(facturas))
}

pub async fn obtener_factura(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Factura>, AppError> {
    Ok(Json(cargar_factura_por_id(&state.db, id).await?))
}

pub async fn crear_factura(
    State(state): State<AppState>,
    Json(payload): Json<CrearFactura>,
) -> Result<(StatusCode, Json<Factura>), AppError> {
    let (status, factura) = crear_factura_interna(&state, payload).await?;
    Ok((status, Json(factura)))
}

pub async fn crear_factura_interna(
    state: &AppState,
    payload: CrearFactura,
) -> Result<(StatusCode, Factura), AppError> {
    // Protección anti-duplicados (idempotencia): si el usuario toca varias veces
    // o la red reintenta la misma factura, devolvemos la ya creada sin volver a descontar stock.
    let idem_key = payload
        .idempotency_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if let Some(ref key) = idem_key {
        if let Some(existing) = state
            .db
            .query_opt(
                "SELECT id FROM facturas WHERE idempotency_key = ?1",
                vec![DbVal::Text(key.clone())],
            )
            .await?
        {
            let existing_id = existing.i64(0)?;
            let factura = cargar_factura_por_id(&state.db, existing_id).await?;
            return Ok((StatusCode::OK, factura));
        }
    }

    let cliente_nombre = payload.cliente_nombre.trim().to_string();
    if cliente_nombre.is_empty() {
        return Err(AppError::BadRequest(
            "El nombre del cliente es obligatorio para emitir la factura".to_string(),
        ));
    }
    if payload.items.is_empty() {
        return Err(AppError::BadRequest(
            "Debe seleccionar al menos un vestuario para alquilar".to_string(),
        ));
    }

    let fecha_alquiler = payload
        .fecha_alquiler
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(hoy_iso);

    let fecha_devolucion = payload.fecha_devolucion.trim().to_string();
    if fecha_devolucion.is_empty() {
        return Err(AppError::BadRequest(
            "Debe especificar la fecha de devolución".to_string(),
        ));
    }

    let d_alq = NaiveDate::parse_from_str(&fecha_alquiler, "%Y-%m-%d").map_err(|_| {
        AppError::BadRequest("Formato inválido en fecha de alquiler (use AAAA-MM-DD)".to_string())
    })?;
    let d_dev = NaiveDate::parse_from_str(&fecha_devolucion, "%Y-%m-%d").map_err(|_| {
        AppError::BadRequest("Formato inválido en fecha de devolución (use AAAA-MM-DD)".to_string())
    })?;
    if d_dev < d_alq {
        return Err(AppError::BadRequest(
            "La fecha de devolución no puede ser anterior a la fecha de alquiler".to_string(),
        ));
    }

    if payload.descuento < 0.0 {
        return Err(AppError::BadRequest(
            "El descuento no puede ser negativo".to_string(),
        ));
    }

    let config = get_configuracion_state(state).await?;

    // Validar primero todos los ítems antes de descontar stock
    let mut detalles_validados = Vec::new();
    let mut subtotal_general = 0.0_f64;
    let mut deposito_sugerido = 0.0_f64;

    for item in &payload.items {
        if item.cantidad <= 0 {
            return Err(AppError::BadRequest(
                "La cantidad de cada vestuario debe ser mayor a 0".to_string(),
            ));
        }

        let r = state
            .db
            .query_opt(
                "SELECT codigo, nombre, talla, categoria, precio_alquiler, deposito, stock_disponible
                 FROM vestuarios WHERE id = ?1",
                vec![DbVal::Int(item.vestuario_id)],
            )
            .await?
            .ok_or_else(|| {
                AppError::NotFound(format!("Vestuario ID {} no encontrado", item.vestuario_id))
            })?;

        let codigo = r.string(0)?;
        let nombre = r.string(1)?;
        let talla = r.string(2)?;
        let categoria = r.string(3)?;
        let precio_base = r.f64(4)?;
        let deposito_unit = r.f64(5)?;
        let stock_disp = r.i64(6)?;

        if stock_disp < item.cantidad {
            return Err(AppError::Conflict(format!(
                "Stock insuficiente para '{}' (disponible: {}, solicitado: {})",
                nombre, stock_disp, item.cantidad
            )));
        }

        let precio_unit = item.precio_unitario.unwrap_or(precio_base);
        if precio_unit < 0.0 {
            return Err(AppError::BadRequest(
                "El precio unitario no puede ser negativo".to_string(),
            ));
        }

        let sub = precio_unit * (item.cantidad as f64);
        subtotal_general += sub;
        deposito_sugerido += deposito_unit * (item.cantidad as f64);

        detalles_validados.push((
            item.vestuario_id,
            codigo,
            nombre,
            talla,
            categoria,
            item.cantidad,
            precio_unit,
            sub,
        ));
    }

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    for (vid, _, _, _, _, cantidad, _, _) in &detalles_validados {
        state
            .db
            .execute(
                "UPDATE vestuarios SET stock_disponible = stock_disponible - ?1, actualizado_en = ?2 WHERE id = ?3",
                vec![DbVal::Int(*cantidad), DbVal::Text(now.clone()), DbVal::Int(*vid)],
            )
            .await?;
    }

    let deposito_total = payload.deposito_total.unwrap_or(deposito_sugerido).max(0.0);
    let total = (subtotal_general - payload.descuento).max(0.0);

    let next_num = state
        .db
        .query_opt("SELECT COALESCE(MAX(id), 0) + 1 FROM facturas", vec![])
        .await?
        .map(|r| r.i64(0))
        .transpose()?
        .unwrap_or(1);

    let year = Local::now().format("%Y");
    let prefijo = if config.prefijo_factura.trim().is_empty() {
        "FAC"
    } else {
        config.prefijo_factura.trim()
    };
    let numero_factura = format!("{}-{}-{:04}", prefijo, year, next_num);
    let codigo_verificacion = Uuid::new_v4()
        .simple()
        .to_string()
        .chars()
        .take(12)
        .collect::<String>()
        .to_uppercase();

    // Generar link de pago automático en Wompi (Nequi + PSE + Tarjetas) si está configurado,
    // o usar el link de pago fijo configurado en Ajustes.
    let monto_cobro = total + deposito_total;
    let (link_pago, wompi_link_id) = if let Some(ref wompi_key) = state.wompi_private_key {
        match pagos::crear_link_wompi(
            wompi_key,
            &numero_factura,
            &config.nombre_almacen,
            &cliente_nombre,
            monto_cobro,
        )
        .await
        {
            Ok(creado) => (creado.url, creado.id),
            Err(err) => {
                tracing::warn!(
                    "No se pudo generar link Wompi para {}: {}",
                    numero_factura,
                    err
                );
                (config.link_pago_base.clone(), String::new())
            }
        }
    } else {
        (config.link_pago_base.clone(), String::new())
    };

    let tipo_doc = if payload.cliente_tipo_doc.trim().is_empty() {
        "CC".to_string()
    } else {
        payload.cliente_tipo_doc.trim().to_uppercase()
    };

    state
        .db
        .execute(
            "INSERT INTO facturas (
                numero_factura, codigo_verificacion, nombre_almacen, nit_almacen,
                telefono_almacen, direccion_almacen, cliente_nombre, cliente_telefono,
                cliente_documento, cliente_tipo_doc, cliente_email,
                fecha_alquiler, fecha_devolucion, estado,
                subtotal, descuento, deposito_total, total, notas, creado_en,
                idempotency_key, link_pago, wompi_link_id, pago_estado
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'ACTIVO', ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, 'PENDIENTE')",
            vec![
                DbVal::Text(numero_factura.clone()),
                DbVal::Text(codigo_verificacion),
                DbVal::Text(config.nombre_almacen),
                DbVal::Text(config.nit),
                DbVal::Text(config.telefono),
                DbVal::Text(config.direccion),
                DbVal::Text(cliente_nombre),
                DbVal::Text(payload.cliente_telefono.trim().to_string()),
                DbVal::Text(payload.cliente_documento.trim().to_string()),
                DbVal::Text(tipo_doc),
                DbVal::Text(payload.cliente_email.trim().to_string()),
                DbVal::Text(fecha_alquiler),
                DbVal::Text(fecha_devolucion),
                DbVal::Float(subtotal_general),
                DbVal::Float(payload.descuento),
                DbVal::Float(deposito_total),
                DbVal::Float(total),
                DbVal::Text(payload.notas.trim().to_string()),
                DbVal::Text(now),
                DbVal::from(idem_key),
                DbVal::Text(link_pago),
                DbVal::Text(wompi_link_id),
            ],
        )
        .await?;

    let factura_id = state
        .db
        .query_opt(
            "SELECT id FROM facturas WHERE numero_factura = ?1",
            vec![DbVal::Text(numero_factura)],
        )
        .await?
        .ok_or_else(|| AppError::Internal("No se pudo obtener el ID de la factura".to_string()))?
        .i64(0)?;

    for (vid, codigo, nombre, talla, categoria, cantidad, precio_unit, sub) in detalles_validados {
        state
            .db
            .execute(
                "INSERT INTO factura_items (
                    factura_id, vestuario_id, codigo_vestuario, nombre_vestuario,
                    talla, categoria, cantidad, precio_unitario, subtotal
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                vec![
                    DbVal::Int(factura_id),
                    DbVal::Int(vid),
                    DbVal::Text(codigo),
                    DbVal::Text(nombre),
                    DbVal::Text(talla),
                    DbVal::Text(categoria),
                    DbVal::Int(cantidad),
                    DbVal::Float(precio_unit),
                    DbVal::Float(sub),
                ],
            )
            .await?;
    }

    let factura = cargar_factura_por_id(&state.db, factura_id).await?;
    Ok((StatusCode::CREATED, factura))
}

pub async fn devolver_factura(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    payload: Option<Json<DevolverFacturaRequest>>,
) -> Result<Json<Factura>, AppError> {
    let factura = cargar_factura_por_id(&state.db, id).await?;
    if factura.estado != "ACTIVO" {
        return Err(AppError::Conflict(format!(
            "La factura {} ya se encuentra en estado '{}'",
            factura.numero_factura, factura.estado
        )));
    }

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let nota_extra = payload
        .map(|p| p.notas_devolucion.trim().to_string())
        .unwrap_or_default();

    let nuevas_notas = if nota_extra.is_empty() {
        factura.notas.clone()
    } else if factura.notas.is_empty() {
        format!("Devolución: {}", nota_extra)
    } else {
        format!("{}\nDevolución: {}", factura.notas, nota_extra)
    };

    for item in &factura.items {
        if let Some(vid) = item.vestuario_id {
            state
                .db
                .execute(
                    "UPDATE vestuarios
                     SET stock_disponible = MIN(stock_total, stock_disponible + ?1), actualizado_en = ?2
                     WHERE id = ?3",
                    vec![
                        DbVal::Int(item.cantidad),
                        DbVal::Text(now.clone()),
                        DbVal::Int(vid),
                    ],
                )
                .await?;
        }
    }

    state
        .db
        .execute(
            "UPDATE facturas SET estado = 'DEVUELTO', fecha_devuelto_real = ?1, notas = ?2 WHERE id = ?3",
            vec![DbVal::Text(now), DbVal::Text(nuevas_notas), DbVal::Int(id)],
        )
        .await?;

    Ok(Json(cargar_factura_por_id(&state.db, id).await?))
}

pub async fn anular_factura(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Factura>, AppError> {
    let factura = cargar_factura_por_id(&state.db, id).await?;
    if factura.estado == "ANULADO" {
        return Err(AppError::Conflict("Esta factura ya está anulada".to_string()));
    }

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    if factura.estado == "ACTIVO" {
        for item in &factura.items {
            if let Some(vid) = item.vestuario_id {
                state
                    .db
                    .execute(
                        "UPDATE vestuarios
                         SET stock_disponible = MIN(stock_total, stock_disponible + ?1), actualizado_en = ?2
                         WHERE id = ?3",
                        vec![
                            DbVal::Int(item.cantidad),
                            DbVal::Text(now.clone()),
                            DbVal::Int(vid),
                        ],
                    )
                    .await?;
            }
        }
    }

    state
        .db
        .execute(
            "UPDATE facturas SET estado = 'ANULADO' WHERE id = ?1",
            vec![DbVal::Int(id)],
        )
        .await?;

    Ok(Json(cargar_factura_por_id(&state.db, id).await?))
}

pub async fn actualizar_pago(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<ActualizarPagoRequest>,
) -> Result<Json<Factura>, AppError> {
    let estado = payload.pago_estado.trim().to_uppercase();
    if estado != "PAGADO" && estado != "PENDIENTE" {
        return Err(AppError::BadRequest(
            "Estado de pago inválido (use PAGADO o PENDIENTE)".to_string(),
        ));
    }

    let _ = cargar_factura_por_id(&state.db, id).await?;
    state
        .db
        .execute(
            "UPDATE facturas SET pago_estado = ?1 WHERE id = ?2",
            vec![DbVal::Text(estado), DbVal::Int(id)],
        )
        .await?;

    Ok(Json(cargar_factura_por_id(&state.db, id).await?))
}

pub async fn regenerar_link_pago(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Factura>, AppError> {
    let factura = cargar_factura_por_id(&state.db, id).await?;
    let wompi_key = state.wompi_private_key.as_deref().ok_or_else(|| {
        AppError::BadRequest(
            "Wompi no está configurado aún. Agrega la variable WOMPI_PRIVATE_KEY en Render para generar links automáticos de Nequi y PSE.".to_string(),
        )
    })?;

    let monto_cobro = factura.total + factura.deposito_total;
    let creado = pagos::crear_link_wompi(
        wompi_key,
        &factura.numero_factura,
        &factura.nombre_almacen,
        &factura.cliente_nombre,
        monto_cobro,
    )
    .await
    .map_err(AppError::BadRequest)?;

    state
        .db
        .execute(
            "UPDATE facturas SET link_pago = ?1, wompi_link_id = ?2 WHERE id = ?3",
            vec![
                DbVal::Text(creado.url),
                DbVal::Text(creado.id),
                DbVal::Int(id),
            ],
        )
        .await?;

    Ok(Json(cargar_factura_por_id(&state.db, id).await?))
}

/// Receptor oficial de Eventos (Webhook) de Wompi Colombia.
/// Verifica la firma criptográfica SHA-256 con `WOMPI_EVENTS_SECRET` y marca
/// automáticamente la factura como PAGADA cuando `transaction.status == "APPROVED"`.
pub async fn webhook_wompi(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, AppError> {
    let secret = state.wompi_events_secret.as_deref().ok_or_else(|| {
        AppError::BadRequest(
            "WOMPI_EVENTS_SECRET no está configurado en el servidor".to_string(),
        )
    })?;

    let header_checksum = headers
        .get("x-event-checksum")
        .and_then(|h| h.to_str().ok());

    if !pagos::verificar_firma_wompi(&payload, header_checksum, secret) {
        tracing::warn!("Webhook Wompi rechazado: firma SHA-256 inválida");
        return Err(AppError::Unauthorized(
            "Firma de evento Wompi inválida".to_string(),
        ));
    }

    let event = payload
        .get("event")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    if event != "transaction.updated" {
        return Ok(Json(json!({ "ok": true, "ignored": event })));
    }

    let tx = match payload.get("data").and_then(|d| d.get("transaction")) {
        Some(t) => t,
        None => return Ok(Json(json!({ "ok": true, "ignored": "sin transacción" }))),
    };

    let status = tx.get("status").and_then(|v| v.as_str()).unwrap_or("");
    let payment_link_id = tx
        .get("payment_link_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if status != "APPROVED" {
        return Ok(Json(json!({ "ok": true, "status": status })));
    }

    let Some(link_id) = payment_link_id else {
        return Ok(Json(json!({ "ok": true, "ignored": "sin payment_link_id" })));
    };

    let tx_id = tx
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let metodo = tx
        .get("payment_method_type")
        .and_then(|v| v.as_str())
        .unwrap_or("WOMPI")
        .to_string();
    let expected_url = format!("https://checkout.wompi.co/l/{}", link_id);
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    let affected = state
        .db
        .execute(
            "UPDATE facturas
             SET pago_estado = 'PAGADO',
                 pago_metodo = ?1,
                 pago_referencia = ?2,
                 pago_fecha = ?3,
                 wompi_link_id = ?4
             WHERE wompi_link_id = ?4 OR link_pago = ?5",
            vec![
                DbVal::Text(metodo.clone()),
                DbVal::Text(tx_id.clone()),
                DbVal::Text(now),
                DbVal::Text(link_id.to_string()),
                DbVal::Text(expected_url),
            ],
        )
        .await?;

    tracing::info!(
        "Webhook Wompi APPROVED procesado: link_id={}, tx_id={}, metodo={}, facturas_actualizadas={}",
        link_id,
        tx_id,
        metodo,
        affected
    );

    Ok(Json(json!({
        "ok": true,
        "updated": affected,
        "payment_link_id": link_id,
        "transaction_id": tx_id
    })))
}

/// Emite una factura electrónica validada ante la DIAN mediante la API de Alegra Colombia.
pub async fn emitir_alegra(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    payload: Option<Json<EmitirAlegraRequest>>,
) -> Result<Json<Factura>, AppError> {
    let req = payload.map(|p| p.0).unwrap_or_default();
    let mut factura = cargar_factura_por_id(&state.db, id).await?;

    if factura.estado == "ANULADO" {
        return Err(AppError::Conflict(
            "No se puede emitir ante la DIAN una factura anulada".to_string(),
        ));
    }
    if !factura.alegra_id.is_empty() && factura.alegra_estado == "EMITIDA_DIAN" {
        return Err(AppError::Conflict(format!(
            "Esta factura ya fue emitida ante la DIAN en Alegra ({})",
            if factura.alegra_numero.is_empty() {
                &factura.alegra_id
            } else {
                &factura.alegra_numero
            }
        )));
    }

    // Actualizar datos fiscales del cliente si el usuario los completó en el diálogo de emisión
    let nuevo_doc = req
        .cliente_documento
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| factura.cliente_documento.clone());
    let nuevo_tipo = req
        .cliente_tipo_doc
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_uppercase())
        .unwrap_or_else(|| {
            if factura.cliente_tipo_doc.is_empty() {
                "CC".to_string()
            } else {
                factura.cliente_tipo_doc.clone()
            }
        });
    let nuevo_email = req
        .cliente_email
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| factura.cliente_email.clone());

    if nuevo_doc != factura.cliente_documento
        || nuevo_tipo != factura.cliente_tipo_doc
        || nuevo_email != factura.cliente_email
    {
        state
            .db
            .execute(
                "UPDATE facturas SET cliente_documento = ?1, cliente_tipo_doc = ?2, cliente_email = ?3 WHERE id = ?4",
                vec![
                    DbVal::Text(nuevo_doc.clone()),
                    DbVal::Text(nuevo_tipo.clone()),
                    DbVal::Text(nuevo_email.clone()),
                    DbVal::Int(id),
                ],
            )
            .await?;
        factura.cliente_documento = nuevo_doc;
        factura.cliente_tipo_doc = nuevo_tipo;
        factura.cliente_email = nuevo_email;
    }

    let (alegra_email, alegra_token) = get_alegra_credentials(&state).await?.ok_or_else(|| {
        AppError::BadRequest(
            "Alegra no está configurado aún. Ingresa tu correo y Token API de Alegra en Ajustes (o configura ALEGRA_EMAIL y ALEGRA_TOKEN en Render).".to_string(),
        )
    })?;

    let config = get_configuracion_state(&state).await?;
    let aplicar_iva = req.aplicar_iva.unwrap_or(config.alegra_aplicar_iva);
    if aplicar_iva && config.alegra_tax_id.trim().is_empty() {
        return Err(AppError::BadRequest(
            "Tienes activado el IVA para Alegra, pero falta elegir el impuesto (Tax ID) en Ajustes → Alegra.".to_string(),
        ));
    }

    let timbrar_dian = req.timbrar_dian.unwrap_or(config.alegra_timbrar_dian);
    let forma_pago = req
        .forma_pago
        .unwrap_or_else(|| "CASH".to_string());
    let metodo_pago = req.metodo_pago.unwrap_or_else(|| {
        if !factura.pago_metodo.is_empty() {
            factura.pago_metodo.clone()
        } else {
            "cash".to_string()
        }
    });

    let obs_extra = req
        .observaciones
        .as_deref()
        .map(str::trim)
        .unwrap_or("");
    let mut observaciones = format!(
        "Alquiler de vestuario ({}) · Fecha alquiler: {} · Devolución: {}",
        factura.numero_factura, factura.fecha_alquiler, factura.fecha_devolucion
    );
    if factura.deposito_total > 0.0 {
        observaciones.push_str(&format!(
            " · Depósito reembolsable: {}{:.0}",
            config.moneda, factura.deposito_total
        ));
    }
    if !factura.notas.is_empty() {
        observaciones.push_str(&format!(" · {}", factura.notas));
    }
    if !obs_extra.is_empty() {
        observaciones.push_str(&format!(" · {}", obs_extra));
    }

    let opts = AlegraEmitOptions {
        plantilla_id: config.alegra_plantilla_id.clone(),
        item_id: config.alegra_item_id.clone(),
        aplicar_iva,
        tax_id: config.alegra_tax_id.clone(),
        timbrar_dian,
        forma_pago,
        metodo_pago,
        observaciones,
    };

    let client = AlegraClient::new(
        &alegra_email,
        &alegra_token,
        state.alegra_base_url.as_deref(),
    )
    .map_err(AppError::BadRequest)?;

    match client.emitir_factura(&factura, &opts).await {
        Ok(res) => {
            let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            state
                .db
                .execute(
                    "UPDATE facturas
                     SET alegra_id = ?1,
                         alegra_numero = ?2,
                         alegra_cufe = ?3,
                         alegra_estado = ?4,
                         alegra_pdf_url = ?5,
                         alegra_xml_url = ?6,
                         alegra_error = '',
                         alegra_emitida_en = ?7
                     WHERE id = ?8",
                    vec![
                        DbVal::Text(res.id.clone()),
                        DbVal::Text(res.numero.clone()),
                        DbVal::Text(res.cufe.clone()),
                        DbVal::Text(res.estado.clone()),
                        DbVal::Text(res.pdf_url.clone()),
                        DbVal::Text(res.xml_url.clone()),
                        DbVal::Text(now),
                        DbVal::Int(id),
                    ],
                )
                .await?;

            // Si Alegra creó/resolvió automáticamente el ítem de alquiler, guardarlo en configuración
            if config.alegra_item_id.trim().is_empty() && !res.item_id_usado.is_empty() {
                let _ = state
                    .db
                    .execute(
                        "UPDATE configuracion SET alegra_item_id = ?1 WHERE id = 1",
                        vec![DbVal::Text(res.item_id_usado)],
                    )
                    .await;
            }

            tracing::info!(
                "Factura {} emitida en Alegra DIAN: id={}, num={}, estado={}",
                factura.numero_factura,
                res.id,
                res.numero,
                res.estado
            );

            Ok(Json(cargar_factura_por_id(&state.db, id).await?))
        }
        Err(err) => {
            let _ = state
                .db
                .execute(
                    "UPDATE facturas SET alegra_estado = 'ERROR', alegra_error = ?1 WHERE id = ?2",
                    vec![DbVal::Text(err.clone()), DbVal::Int(id)],
                )
                .await;
            Err(AppError::BadRequest(err))
        }
    }
}

/// Consulta nuevamente en Alegra el estado DIAN, CUFE, PDF y XML de una factura ya emitida.
pub async fn sincronizar_alegra(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Factura>, AppError> {
    let factura = cargar_factura_por_id(&state.db, id).await?;
    if factura.alegra_id.trim().is_empty() {
        return Err(AppError::BadRequest(
            "Esta factura aún no ha sido enviada a Alegra".to_string(),
        ));
    }

    let (alegra_email, alegra_token) = get_alegra_credentials(&state).await?.ok_or_else(|| {
        AppError::BadRequest("Credenciales de Alegra no configuradas".to_string())
    })?;

    let client = AlegraClient::new(
        &alegra_email,
        &alegra_token,
        state.alegra_base_url.as_deref(),
    )
    .map_err(AppError::BadRequest)?;

    let res = client
        .consultar_factura(&factura.alegra_id)
        .await
        .map_err(AppError::BadRequest)?;

    state
        .db
        .execute(
            "UPDATE facturas
             SET alegra_numero = CASE WHEN ?1 != '' THEN ?1 ELSE alegra_numero END,
                 alegra_cufe = CASE WHEN ?2 != '' THEN ?2 ELSE alegra_cufe END,
                 alegra_estado = CASE WHEN ?3 != '' THEN ?3 ELSE alegra_estado END,
                 alegra_pdf_url = CASE WHEN ?4 != '' THEN ?4 ELSE alegra_pdf_url END,
                 alegra_xml_url = CASE WHEN ?5 != '' THEN ?5 ELSE alegra_xml_url END,
                 alegra_error = ''
             WHERE id = ?6",
            vec![
                DbVal::Text(res.numero),
                DbVal::Text(res.cufe),
                DbVal::Text(res.estado),
                DbVal::Text(res.pdf_url),
                DbVal::Text(res.xml_url),
                DbVal::Int(id),
            ],
        )
        .await?;

    Ok(Json(cargar_factura_por_id(&state.db, id).await?))
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub async fn factura_html(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Html<String>, AppError> {
    let factura = cargar_factura_por_id(&state.db, id).await?;
    let config = get_configuracion_state(&state).await?;
    let moneda = escape_html(&config.moneda);

    let mut rows_html = String::new();
    let mut total_unidades = 0_i64;
    for item in &factura.items {
        total_unidades += item.cantidad;
        rows_html.push_str(&format!(
            "<tr>
                <td>
                    <strong>{}</strong>
                    <div class=\"sub\">{} · Talla {} · {}</div>
                </td>
                <td class=\"num\">{}</td>
                <td class=\"num\">{}{:.2}</td>
                <td class=\"num\"><strong>{}{:.2}</strong></td>
            </tr>",
            escape_html(&item.nombre_vestuario),
            escape_html(&item.codigo_vestuario),
            escape_html(&item.talla),
            escape_html(&item.categoria),
            item.cantidad,
            moneda,
            item.precio_unitario,
            moneda,
            item.subtotal
        ));
    }

    let estado_badge = match (factura.estado.as_str(), factura.esta_vencida) {
        ("ACTIVO", true) => "<span class=\"badge vencido\">VENCIDO</span>",
        ("ACTIVO", false) => "<span class=\"badge activo\">ACTIVO</span>",
        ("DEVUELTO", _) => "<span class=\"badge devuelto\">DEVUELTO</span>",
        _ => "<span class=\"badge anulado\">ANULADO</span>",
    };

    let info_extra = [
        (!factura.nit_almacen.is_empty()).then(|| format!("NIT/RUT: {}", escape_html(&factura.nit_almacen))),
        (!factura.telefono_almacen.is_empty()).then(|| format!("Tel: {}", escape_html(&factura.telefono_almacen))),
        (!factura.direccion_almacen.is_empty()).then(|| escape_html(&factura.direccion_almacen)),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");

    let html = format!(
        r#"<!DOCTYPE html>
<html lang="es">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>Factura Electrónica {num} - {almacen}</title>
<style>
  :root {{ --primary: #0e3846; --accent: #ffce00; --text: #0b242d; --muted: #546b73; --bg: #f5f8f9; }}
  * {{ box-sizing: border-box; }}
  body {{ font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; margin: 0; padding: 16px; background: var(--bg); color: var(--text); }}
  .invoice {{ max-width: 680px; margin: 0 auto; background: #fff; border-radius: 16px; overflow: hidden; box-shadow: 0 10px 30px rgba(14,56,70,0.1); }}
  .header {{ background: linear-gradient(135deg, #0e3846 0%, #07212b 100%); color: #fff; border-bottom: 3px solid #ffce00; padding: 22px 24px; display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; flex-wrap: wrap; }}
  .brand-logo-inv {{ height: 42px; width: auto; max-width: 170px; object-fit: contain; display: block; margin-bottom: 8px; border-radius: 8px; }}
  .brand h1 {{ margin: 0; font-size: 22px; letter-spacing: -0.02em; color: #ffce00; }}
  .brand p {{ margin: 4px 0 0; font-size: 12px; opacity: 0.9; }}
  .doc-meta {{ text-align: right; }}
  .doc-meta .label {{ font-size: 11px; text-transform: uppercase; letter-spacing: 0.08em; opacity: 0.85; }}
  .doc-meta .number {{ font-size: 18px; font-weight: 700; margin-top: 2px; }}
  .badge {{ display: inline-block; padding: 3px 10px; border-radius: 999px; font-size: 11px; font-weight: 700; margin-top: 6px; }}
  .badge.activo {{ background: #fef3c7; color: #92400e; }}
  .badge.vencido {{ background: #fee2e2; color: #991b1b; }}
  .badge.devuelto {{ background: #d1fae5; color: #065f46; }}
  .badge.anulado {{ background: #e5e7eb; color: #374151; }}
  .body {{ padding: 20px 24px; }}
  .grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: 12px; margin-bottom: 20px; }}
  .box {{ background: #faf7f8; border: 1px solid #ede5e8; border-radius: 10px; padding: 12px; }}
  .box .k {{ font-size: 11px; text-transform: uppercase; color: var(--muted); font-weight: 600; }}
  .box .v {{ font-size: 15px; font-weight: 700; margin-top: 4px; }}
  .box.highlight {{ border-color: #b7d3dc; background: #eaf3f6; }}
  .box.highlight .v {{ color: var(--primary); }}
  table {{ width: 100%; border-collapse: collapse; margin: 12px 0 18px; }}
  th {{ text-align: left; font-size: 11px; text-transform: uppercase; color: var(--muted); border-bottom: 2px solid #ede5e8; padding: 8px 6px; }}
  td {{ padding: 10px 6px; border-bottom: 1px solid #f2ecef; font-size: 14px; vertical-align: top; }}
  td .sub {{ font-size: 11px; color: var(--muted); margin-top: 2px; }}
  th.num, td.num {{ text-align: right; white-space: nowrap; }}
  .totals {{ margin-left: auto; max-width: 280px; }}
  .totals .row {{ display: flex; justify-content: space-between; padding: 5px 0; font-size: 14px; }}
  .totals .row.grand {{ font-size: 18px; font-weight: 800; color: var(--primary); border-top: 2px solid #ede5e8; padding-top: 10px; margin-top: 6px; }}
  .notes {{ margin-top: 16px; padding: 12px; background: #faf7f8; border-radius: 10px; font-size: 13px; color: var(--muted); }}
  .footer {{ border-top: 1px dashed #ddd2d6; padding: 16px 24px; font-size: 12px; color: var(--muted); text-align: center; }}
  .code {{ font-family: monospace; font-size: 11px; margin-top: 6px; letter-spacing: 0.08em; }}
  .actions {{ max-width: 680px; margin: 14px auto 0; display: flex; gap: 10px; justify-content: center; }}
  .btn {{ background: var(--primary); color: #fff; border: none; padding: 12px 20px; border-radius: 10px; font-size: 14px; font-weight: 600; cursor: pointer; }}
  .btn.secondary {{ background: #fff; color: var(--text); border: 1px solid #d7ccd0; }}
  @media print {{
    body {{ background: #fff; padding: 0; }}
    .invoice {{ box-shadow: none; border-radius: 0; }}
    .actions {{ display: none; }}
  }}
</style>
</head>
<body>
  <div class="invoice">
    <div class="header">
      <div class="brand">
        <img class="brand-logo-inv" src="/logo-marisofi.jpg" alt="{almacen}" onerror="this.style.display='none'">
        <h1>{almacen}</h1>
        <p>Factura Electrónica de Alquiler de Vestuarios</p>
        {info_extra_html}
      </div>
      <div class="doc-meta">
        <div class="label">Factura Electrónica</div>
        <div class="number">{num}</div>
        {estado_badge}
      </div>
    </div>
    <div class="body">
      <div class="grid">
        <div class="box">
          <div class="k">Cliente</div>
          <div class="v">{cliente}</div>
          {cliente_extra}
        </div>
        <div class="box">
          <div class="k">Fecha de Alquiler</div>
          <div class="v">{fecha_alquiler}</div>
        </div>
        <div class="box highlight">
          <div class="k">Fecha para Devolver</div>
          <div class="v">{fecha_devolucion}</div>
        </div>
      </div>

      <table>
        <thead>
          <tr>
            <th>Vestuario Alquilado</th>
            <th class="num">Cant.</th>
            <th class="num">Unit.</th>
            <th class="num">Subtotal</th>
          </tr>
        </thead>
        <tbody>
          {rows_html}
        </tbody>
      </table>

      <div class="totals">
        <div class="row"><span>Total prendas</span><span>{total_unidades}</span></div>
        <div class="row"><span>Subtotal alquiler</span><span>{moneda}{subtotal:.2}</span></div>
        {descuento_row}
        <div class="row grand"><span>Total Alquiler</span><span>{moneda}{total:.2}</span></div>
        {deposito_row}
        {total_retiro_row}
      </div>

      {dian_box_html}
      {pago_box_html}
      {notas_html}
    </div>
    <div class="footer">
      <div>{mensaje_pie}</div>
      <div class="code">Código Electrónico de Verificación: {codigo_ver} · Emitida: {creado_en}</div>
    </div>
  </div>
  <div class="actions">
    <button class="btn" onclick="window.print()">Imprimir / Guardar PDF</button>
    <button class="btn secondary" onclick="window.close()">Cerrar</button>
  </div>
</body>
</html>"#,
        num = escape_html(&factura.numero_factura),
        almacen = escape_html(&factura.nombre_almacen),
        info_extra_html = if info_extra.is_empty() {
            String::new()
        } else {
            format!("<p>{}</p>", info_extra)
        },
        estado_badge = estado_badge,
        cliente = escape_html(&factura.cliente_nombre),
        cliente_extra = {
            let mut parts = Vec::new();
            if !factura.cliente_documento.is_empty() {
                parts.push(format!("Doc: {}", escape_html(&factura.cliente_documento)));
            }
            if !factura.cliente_telefono.is_empty() {
                parts.push(format!("Tel: {}", escape_html(&factura.cliente_telefono)));
            }
            if parts.is_empty() {
                String::new()
            } else {
                format!("<div style=\"font-size:12px;color:#6b5f66;margin-top:3px;\">{}</div>", parts.join(" · "))
            }
        },
        fecha_alquiler = escape_html(&factura.fecha_alquiler),
        fecha_devolucion = escape_html(&factura.fecha_devolucion),
        rows_html = rows_html,
        total_unidades = total_unidades,
        moneda = moneda,
        subtotal = factura.subtotal,
        descuento_row = if factura.descuento > 0.0 {
            format!("<div class=\"row\"><span>Descuento</span><span>-{}{:.2}</span></div>", moneda, factura.descuento)
        } else {
            String::new()
        },
        total = factura.total,
        deposito_row = if factura.deposito_total > 0.0 {
            format!("<div class=\"row\" style=\"color:#6b5f66;\"><span>Depósito / Garantía</span><span>{}{:.2}</span></div>", moneda, factura.deposito_total)
        } else {
            String::new()
        },
        total_retiro_row = if factura.deposito_total > 0.0 {
            format!(
                "<div class=\"row\" style=\"font-weight:800;border-top:1px solid #ede5e8;padding-top:6px;margin-top:4px;\"><span>Total a pagar para retirar</span><span>{}{:.2}</span></div>",
                moneda,
                factura.total + factura.deposito_total
            )
        } else {
            String::new()
        },
        dian_box_html = if !factura.alegra_id.is_empty() {
            let num_dian = if factura.alegra_numero.is_empty() {
                &factura.alegra_id
            } else {
                &factura.alegra_numero
            };
            let cufe_line = if !factura.alegra_cufe.is_empty() {
                format!(
                    "<div style=\"margin-top:4px;font-family:monospace;font-size:11px;word-break:break-all;\"><strong>CUFE:</strong> {}</div>",
                    escape_html(&factura.alegra_cufe)
                )
            } else {
                String::new()
            };
            let pdf_line = if !factura.alegra_pdf_url.is_empty() {
                format!(
                    "<div style=\"margin-top:6px;\"><a href=\"{u}\" target=\"_blank\" style=\"color:#065f46;font-weight:700;\">Descargar Representación Gráfica PDF DIAN (Alegra)</a></div>",
                    u = escape_html(&factura.alegra_pdf_url)
                )
            } else {
                String::new()
            };
            format!(
                "<div style=\"margin-top:16px;padding:14px;background:#e7f7ef;border:1px solid #a7e3c5;border-radius:10px;font-size:13px;color:#065f46;\"><strong>✓ Factura Electrónica DIAN (Alegra): {}</strong> · Estado: {}{}{}</div>",
                escape_html(num_dian),
                escape_html(&factura.alegra_estado),
                cufe_line,
                pdf_line
            )
        } else {
            String::new()
        },
        pago_box_html = {
            let mut parts = Vec::new();
            if factura.pago_estado == "PAGADO" {
                let detalle = [
                    (!factura.pago_metodo.is_empty()).then(|| format!("Método: {}", escape_html(&factura.pago_metodo))),
                    (!factura.pago_referencia.is_empty()).then(|| format!("Ref: {}", escape_html(&factura.pago_referencia))),
                    factura.pago_fecha.as_ref().map(|d| format!("Fecha: {}", escape_html(d))),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
                parts.push(format!(
                    "<div style=\"color:#065f46;font-weight:700;\">✓ PAGO CONFIRMADO{}</div>",
                    if detalle.is_empty() { String::new() } else { format!(" ({})", detalle) }
                ));
            } else {
                if !factura.link_pago.is_empty() {
                    let url_esc = escape_html(&factura.link_pago);
                    parts.push(format!(
                        "<div><strong>Link de pago (Nequi / PSE / Tarjetas):</strong><br><a href=\"{u}\" target=\"_blank\" style=\"color:#0e3846;word-break:break-all;font-weight:700;\">{u}</a></div>",
                        u = url_esc
                    ));
                }
                if !config.nequi_numero.is_empty() {
                    parts.push(format!(
                        "<div style=\"margin-top:6px;\"><strong>Transferencia directa Nequi:</strong> {}</div>",
                        escape_html(&config.nequi_numero)
                    ));
                }
            }
            if parts.is_empty() {
                String::new()
            } else {
                let bg = if factura.pago_estado == "PAGADO" {
                    "background:#e7f7ef;border:1px solid #a7e3c5;"
                } else {
                    "background:#fdf6e7;border:1px solid #ead4a3;"
                };
                format!(
                    "<div style=\"margin-top:16px;padding:14px;{}border-radius:10px;font-size:13px;\">{}</div>",
                    bg,
                    parts.join("")
                )
            }
        },
        notas_html = if factura.notas.is_empty() {
            String::new()
        } else {
            format!("<div class=\"notes\"><strong>Notas:</strong> {}</div>", escape_html(&factura.notas))
        },
        mensaje_pie = escape_html(&config.mensaje_pie),
        codigo_ver = escape_html(&factura.codigo_verificacion),
        creado_en = escape_html(&factura.creado_en),
    );

    Ok(Html(html))
}

pub async fn exportar_facturas_csv(
    State(state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let rows = state
        .db
        .query_all("SELECT id FROM facturas ORDER BY id DESC", vec![])
        .await?;

    let mut csv = String::from(
        "\u{FEFF}NumeroFactura,NumeroDIAN,CUFE,Almacen,Cliente,Telefono,Email,FechaAlquiler,FechaDevolucion,Estado,Vestuarios,Total,Deposito\n",
    );

    for r in &rows {
        let id = r.i64(0)?;
        let f = cargar_factura_por_id(&state.db, id).await?;
        let items_str = f
            .items
            .iter()
            .map(|i| format!("{} x{}", i.nombre_vestuario.replace('"', "'"), i.cantidad))
            .collect::<Vec<_>>()
            .join(" | ");
        csv.push_str(&format!(
            "\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",{:.2},{:.2}\n",
            f.numero_factura,
            f.alegra_numero.replace('"', "'"),
            f.alegra_cufe.replace('"', "'"),
            f.nombre_almacen.replace('"', "'"),
            f.cliente_nombre.replace('"', "'"),
            f.cliente_telefono.replace('"', "'"),
            f.cliente_email.replace('"', "'"),
            f.fecha_alquiler,
            f.fecha_devolucion,
            f.estado,
            items_str,
            f.total,
            f.deposito_total
        ));
    }

    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"facturas_marisofi.csv\"",
            ),
        ],
        csv,
    ))
}
