use crate::db::{get_configuracion_state, AppState, DbBackend, DbVal};
use crate::error::AppError;
use crate::handlers::facturas::crear_factura_interna;
use crate::models::{
    AprobarSolicitudRequest, CatalogoPublicoResponse, CrearFactura, CrearFacturaItem,
    CrearSolicitud, FiltroSolicitudes, FiltroVestuarios, RechazarSolicitudRequest, Solicitud,
    SolicitudEstadoPublico, SolicitudItem, VestuarioPublico,
};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use chrono::{Local, NaiveDate};
use serde_json::{json, Value};

fn hoy_iso() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

pub async fn cargar_solicitud_por_id(db: &DbBackend, id: i64) -> Result<Solicitud, AppError> {
    let row = db
        .query_opt(
            "SELECT id, codigo_solicitud, cliente_nombre, cliente_telefono, cliente_documento,
                    cliente_email, fecha_evento, fecha_devolucion, estado, subtotal_estimado,
                    deposito_estimado, notas, factura_id, creado_en, actualizado_en
             FROM solicitudes WHERE id = ?1",
            vec![DbVal::Int(id)],
        )
        .await?
        .ok_or_else(|| AppError::NotFound("Solicitud no encontrada".to_string()))?;

    let mut solicitud = Solicitud {
        id: row.i64(0)?,
        codigo_solicitud: row.string(1)?,
        cliente_nombre: row.string(2)?,
        cliente_telefono: row.string(3)?,
        cliente_documento: row.string(4)?,
        cliente_email: row.string(5)?,
        fecha_evento: row.string(6)?,
        fecha_devolucion: row.string(7)?,
        estado: row.string(8)?,
        subtotal_estimado: row.f64(9)?,
        deposito_estimado: row.f64(10)?,
        notas: row.string(11)?,
        factura_id: row.opt_i64(12)?,
        creado_en: row.string(13)?,
        actualizado_en: row.string(14)?,
        items: Vec::new(),
    };

    let item_rows = db
        .query_all(
            "SELECT id, solicitud_id, vestuario_id, codigo_vestuario, nombre_vestuario,
                    talla, categoria, cantidad, precio_unitario, subtotal
             FROM solicitud_items WHERE solicitud_id = ?1 ORDER BY id ASC",
            vec![DbVal::Int(id)],
        )
        .await?;

    for r in &item_rows {
        solicitud.items.push(SolicitudItem {
            id: r.i64(0)?,
            solicitud_id: r.i64(1)?,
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

    Ok(solicitud)
}

/// Endpoint PÚBLICO (sin login): devuelve información pública del almacén y vestuarios visibles para el cliente.
pub async fn catalogo_publico(
    State(state): State<AppState>,
    Query(filtro): Query<FiltroVestuarios>,
) -> Result<Json<CatalogoPublicoResponse>, AppError> {
    let config = get_configuracion_state(&state).await?;

    if !config.catalogo_activo {
        return Ok(Json(CatalogoPublicoResponse {
            catalogo_activo: false,
            nombre_almacen: config.nombre_almacen,
            telefono: config.telefono,
            whatsapp_tienda: config.whatsapp_tienda,
            direccion: config.direccion,
            moneda: config.moneda,
            catalogo_mensaje: config.catalogo_mensaje,
            categorias: vec![],
            tallas: vec![],
            vestuarios: vec![],
        }));
    }

    // Obtener categorías y tallas existentes para filtros dinámicos
    let cat_rows = state
        .db
        .query_all(
            "SELECT DISTINCT categoria FROM vestuarios WHERE categoria != '' ORDER BY categoria ASC",
            vec![],
        )
        .await?;
    let mut categorias = Vec::with_capacity(cat_rows.len());
    for r in &cat_rows {
        categorias.push(r.string(0)?);
    }

    let talla_rows = state
        .db
        .query_all(
            "SELECT DISTINCT talla FROM vestuarios WHERE talla != '' ORDER BY talla ASC",
            vec![],
        )
        .await?;
    let mut tallas = Vec::with_capacity(talla_rows.len());
    for r in &talla_rows {
        tallas.push(r.string(0)?);
    }

    let mut sql = String::from(
        "SELECT id, codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
                stock_disponible, descripcion, imagen_url
         FROM vestuarios WHERE 1=1",
    );
    let mut values: Vec<DbVal> = Vec::new();
    let mut idx = 1;

    if let Some(q) = filtro.q.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let pattern = format!("%{}%", q);
        sql.push_str(&format!(
            " AND (nombre LIKE ?{} OR codigo LIKE ?{} OR categoria LIKE ?{} OR color LIKE ?{} OR descripcion LIKE ?{})",
            idx, idx + 1, idx + 2, idx + 3, idx + 4
        ));
        for _ in 0..5 {
            values.push(DbVal::Text(pattern.clone()));
        }
        idx += 5;
    }

    if let Some(cat) = filtro
        .categoria
        .as_ref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "Todas")
    {
        sql.push_str(&format!(" AND categoria = ?{}", idx));
        values.push(DbVal::Text(cat.to_string()));
        idx += 1;
    }

    if let Some(talla) = filtro
        .talla
        .as_ref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "Todas")
    {
        sql.push_str(&format!(" AND talla = ?{}", idx));
        values.push(DbVal::Text(talla.to_string()));
    }

    if filtro.solo_disponibles.unwrap_or(false) {
        sql.push_str(" AND stock_disponible > 0");
    }

    // Mostrar disponibles primero y luego por actualización reciente
    sql.push_str(" ORDER BY CASE WHEN stock_disponible > 0 THEN 0 ELSE 1 END ASC, actualizado_en DESC, id DESC");

    let rows = state.db.query_all(&sql, values).await?;
    let mut vestuarios = Vec::with_capacity(rows.len());
    for r in &rows {
        let stock_disp = r.i64(8)?;
        vestuarios.push(VestuarioPublico {
            id: r.i64(0)?,
            codigo: r.string(1)?,
            nombre: r.string(2)?,
            categoria: r.string(3)?,
            talla: r.string(4)?,
            color: r.string(5)?,
            precio_alquiler: r.f64(6)?,
            deposito: r.f64(7)?,
            stock_disponible: stock_disp,
            disponible: stock_disp > 0,
            descripcion: r.string(9)?,
            imagen_url: r.opt_string(10)?,
        });
    }

    let whatsapp = if !config.whatsapp_tienda.trim().is_empty() {
        config.whatsapp_tienda
    } else {
        config.telefono.clone()
    };

    Ok(Json(CatalogoPublicoResponse {
        catalogo_activo: true,
        nombre_almacen: config.nombre_almacen,
        telefono: config.telefono,
        whatsapp_tienda: whatsapp,
        direccion: config.direccion,
        moneda: config.moneda,
        catalogo_mensaje: config.catalogo_mensaje,
        categorias,
        tallas,
        vestuarios,
    }))
}

/// Endpoint PÚBLICO (sin login): crea una solicitud/agendamiento de vestuario en estado PENDIENTE
/// sin descontar stock hasta que el personal del almacén la apruebe.
pub async fn crear_solicitud_publica(
    State(state): State<AppState>,
    Json(payload): Json<CrearSolicitud>,
) -> Result<(StatusCode, Json<Solicitud>), AppError> {
    let config = get_configuracion_state(&state).await?;
    if !config.catalogo_activo {
        return Err(AppError::BadRequest(
            "El catálogo en línea está desactivado temporalmente.".to_string(),
        ));
    }

    let cliente_nombre = payload.cliente_nombre.trim().to_string();
    if cliente_nombre.is_empty() {
        return Err(AppError::BadRequest(
            "Por favor ingresa tu nombre completo".to_string(),
        ));
    }
    let cliente_telefono = payload.cliente_telefono.trim().to_string();
    if cliente_telefono.len() < 7 {
        return Err(AppError::BadRequest(
            "Por favor ingresa un número de teléfono o WhatsApp válido".to_string(),
        ));
    }
    if payload.items.is_empty() {
        return Err(AppError::BadRequest(
            "Debes elegir al menos un vestuario para solicitar".to_string(),
        ));
    }

    let fecha_evento = payload.fecha_evento.trim().to_string();
    let fecha_devolucion = payload.fecha_devolucion.trim().to_string();
    let d_evt = NaiveDate::parse_from_str(&fecha_evento, "%Y-%m-%d").map_err(|_| {
        AppError::BadRequest("Fecha de alquiler inválida (use AAAA-MM-DD)".to_string())
    })?;
    let d_dev = NaiveDate::parse_from_str(&fecha_devolucion, "%Y-%m-%d").map_err(|_| {
        AppError::BadRequest("Fecha de devolución inválida (use AAAA-MM-DD)".to_string())
    })?;
    if d_dev < d_evt {
        return Err(AppError::BadRequest(
            "La fecha de devolución no puede ser anterior a la fecha del evento".to_string(),
        ));
    }

    let mut detalles = Vec::new();
    let mut subtotal_estimado = 0.0_f64;
    let mut deposito_estimado = 0.0_f64;

    for item in &payload.items {
        if item.cantidad <= 0 {
            return Err(AppError::BadRequest(
                "La cantidad solicitada debe ser mayor a 0".to_string(),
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
        let precio = r.f64(4)?;
        let deposito = r.f64(5)?;
        let stock_disp = r.i64(6)?;

        if stock_disp <= 0 {
            return Err(AppError::Conflict(format!(
                "El vestuario '{}' no está disponible en este momento",
                nombre
            )));
        }
        if item.cantidad > stock_disp {
            return Err(AppError::Conflict(format!(
                "Solo hay {} unidad(es) disponible(s) de '{}'",
                stock_disp, nombre
            )));
        }

        let sub = precio * (item.cantidad as f64);
        subtotal_estimado += sub;
        deposito_estimado += deposito * (item.cantidad as f64);
        detalles.push((
            item.vestuario_id,
            codigo,
            nombre,
            talla,
            categoria,
            item.cantidad,
            precio,
            sub,
        ));
    }

    let next_num = state
        .db
        .query_opt("SELECT COALESCE(MAX(id), 0) + 1 FROM solicitudes", vec![])
        .await?
        .map(|r| r.i64(0))
        .transpose()?
        .unwrap_or(1);

    let year = Local::now().format("%Y");
    let codigo_solicitud = format!("SOL-{}-{:04}", year, next_num);
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    state
        .db
        .execute(
            "INSERT INTO solicitudes (
                codigo_solicitud, cliente_nombre, cliente_telefono, cliente_documento,
                cliente_email, fecha_evento, fecha_devolucion, estado,
                subtotal_estimado, deposito_estimado, notas, creado_en, actualizado_en
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'PENDIENTE', ?8, ?9, ?10, ?11, ?12)",
            vec![
                DbVal::Text(codigo_solicitud.clone()),
                DbVal::Text(cliente_nombre),
                DbVal::Text(cliente_telefono),
                DbVal::Text(payload.cliente_documento.trim().to_string()),
                DbVal::Text(payload.cliente_email.trim().to_string()),
                DbVal::Text(fecha_evento),
                DbVal::Text(fecha_devolucion),
                DbVal::Float(subtotal_estimado),
                DbVal::Float(deposito_estimado),
                DbVal::Text(payload.notas.trim().to_string()),
                DbVal::Text(now.clone()),
                DbVal::Text(now),
            ],
        )
        .await?;

    let solicitud_id = state
        .db
        .query_opt(
            "SELECT id FROM solicitudes WHERE codigo_solicitud = ?1",
            vec![DbVal::Text(codigo_solicitud)],
        )
        .await?
        .ok_or_else(|| AppError::Internal("No se pudo obtener ID de la solicitud".to_string()))?
        .i64(0)?;

    for (vid, codigo, nombre, talla, categoria, cantidad, precio, sub) in detalles {
        state
            .db
            .execute(
                "INSERT INTO solicitud_items (
                    solicitud_id, vestuario_id, codigo_vestuario, nombre_vestuario,
                    talla, categoria, cantidad, precio_unitario, subtotal
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                vec![
                    DbVal::Int(solicitud_id),
                    DbVal::Int(vid),
                    DbVal::Text(codigo),
                    DbVal::Text(nombre),
                    DbVal::Text(talla),
                    DbVal::Text(categoria),
                    DbVal::Int(cantidad),
                    DbVal::Float(precio),
                    DbVal::Float(sub),
                ],
            )
            .await?;
    }

    let created = cargar_solicitud_por_id(&state.db, solicitud_id).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

/// Endpoint PÚBLICO: permite a un cliente consultar el estado de su solicitud por su código (ej. SOL-2026-0001).
pub async fn consultar_solicitud_publica(
    State(state): State<AppState>,
    Path(codigo): Path<String>,
) -> Result<Json<SolicitudEstadoPublico>, AppError> {
    let cod = codigo.trim().to_uppercase();
    let row = state
        .db
        .query_opt(
            "SELECT id FROM solicitudes WHERE UPPER(codigo_solicitud) = ?1",
            vec![DbVal::Text(cod)],
        )
        .await?
        .ok_or_else(|| {
            AppError::NotFound(
                "No encontramos ninguna solicitud con ese código. Verifica e intenta de nuevo."
                    .to_string(),
            )
        })?;

    let s = cargar_solicitud_por_id(&state.db, row.i64(0)?).await?;
    Ok(Json(SolicitudEstadoPublico {
        codigo_solicitud: s.codigo_solicitud,
        estado: s.estado,
        cliente_nombre: s.cliente_nombre,
        fecha_evento: s.fecha_evento,
        fecha_devolucion: s.fecha_devolucion,
        subtotal_estimado: s.subtotal_estimado,
        deposito_estimado: s.deposito_estimado,
        creado_en: s.creado_en,
        items: s.items,
    }))
}

// ==================== ENDPOINTS ADMIN (PROTEGIDOS) ====================

pub async fn listar_solicitudes(
    State(state): State<AppState>,
    Query(filtro): Query<FiltroSolicitudes>,
) -> Result<Json<Vec<Solicitud>>, AppError> {
    let mut sql = String::from("SELECT id FROM solicitudes WHERE 1=1");
    let mut values: Vec<DbVal> = Vec::new();
    let mut idx = 1;

    if let Some(q) = filtro.q.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let pattern = format!("%{}%", q);
        sql.push_str(&format!(
            " AND (codigo_solicitud LIKE ?{} OR cliente_nombre LIKE ?{} OR cliente_telefono LIKE ?{} OR cliente_documento LIKE ?{}
                   OR EXISTS (SELECT 1 FROM solicitud_items si WHERE si.solicitud_id = solicitudes.id AND si.nombre_vestuario LIKE ?{}))",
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
        sql.push_str(&format!(" AND estado = ?{}", idx));
        values.push(DbVal::Text(estado.to_uppercase()));
    }

    sql.push_str(" ORDER BY CASE WHEN estado = 'PENDIENTE' THEN 0 ELSE 1 END ASC, id DESC");

    let rows = state.db.query_all(&sql, values).await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        out.push(cargar_solicitud_por_id(&state.db, r.i64(0)?).await?);
    }

    Ok(Json(out))
}

pub async fn obtener_solicitud(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Solicitud>, AppError> {
    Ok(Json(cargar_solicitud_por_id(&state.db, id).await?))
}

/// Aprueba una solicitud pendiente y la convierte en 1 clic en un alquiler/factura real
/// (descontando stock disponible y generando link Wompi si está activo).
pub async fn aprobar_solicitud(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    payload: Option<Json<AprobarSolicitudRequest>>,
) -> Result<Json<Value>, AppError> {
    let req = payload.map(|p| p.0).unwrap_or_default();
    let solicitud = cargar_solicitud_por_id(&state.db, id).await?;

    if solicitud.estado != "PENDIENTE" {
        return Err(AppError::Conflict(format!(
            "La solicitud {} ya se encuentra en estado '{}'",
            solicitud.codigo_solicitud, solicitud.estado
        )));
    }

    let mut factura_items = Vec::with_capacity(solicitud.items.len());
    for it in &solicitud.items {
        let vid = it.vestuario_id.ok_or_else(|| {
            AppError::BadRequest(format!(
                "El vestuario '{}' ya no existe en el inventario",
                it.nombre_vestuario
            ))
        })?;
        factura_items.push(CrearFacturaItem {
            vestuario_id: vid,
            cantidad: it.cantidad,
            precio_unitario: Some(it.precio_unitario),
        });
    }

    let fecha_alquiler = req
        .fecha_alquiler
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            if solicitud.fecha_evento.is_empty() {
                hoy_iso()
            } else {
                solicitud.fecha_evento.clone()
            }
        });
    let fecha_devolucion = req
        .fecha_devolucion
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| solicitud.fecha_devolucion.clone());

    let notas_final = req
        .notas
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            if solicitud.notas.is_empty() {
                format!("Originada desde solicitud {}", solicitud.codigo_solicitud)
            } else {
                format!(
                    "Solicitud {}: {}",
                    solicitud.codigo_solicitud, solicitud.notas
                )
            }
        });

    let crear_fac = CrearFactura {
        cliente_nombre: solicitud.cliente_nombre.clone(),
        cliente_telefono: solicitud.cliente_telefono.clone(),
        cliente_documento: solicitud.cliente_documento.clone(),
        cliente_tipo_doc: "CC".to_string(),
        cliente_email: solicitud.cliente_email.clone(),
        fecha_alquiler: Some(fecha_alquiler),
        fecha_devolucion,
        descuento: req.descuento,
        deposito_total: req.deposito_total,
        notas: notas_final,
        idempotency_key: Some(format!("sol-{}", solicitud.id)),
        items: factura_items,
    };

    let (_status, factura) = crear_factura_interna(&state, crear_fac).await?;

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    state
        .db
        .execute(
            "UPDATE solicitudes SET estado = 'APROBADA', factura_id = ?1, actualizado_en = ?2 WHERE id = ?3",
            vec![DbVal::Int(factura.id), DbVal::Text(now), DbVal::Int(id)],
        )
        .await?;

    let updated_sol = cargar_solicitud_por_id(&state.db, id).await?;
    Ok(Json(json!({
        "ok": true,
        "solicitud": updated_sol,
        "factura": factura
    })))
}

pub async fn rechazar_solicitud(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    payload: Option<Json<RechazarSolicitudRequest>>,
) -> Result<Json<Solicitud>, AppError> {
    let solicitud = cargar_solicitud_por_id(&state.db, id).await?;
    if solicitud.estado != "PENDIENTE" {
        return Err(AppError::Conflict(format!(
            "La solicitud {} ya se encuentra en estado '{}'",
            solicitud.codigo_solicitud, solicitud.estado
        )));
    }

    let motivo = payload
        .map(|p| p.motivo.trim().to_string())
        .unwrap_or_default();
    let nuevas_notas = if motivo.is_empty() {
        solicitud.notas
    } else if solicitud.notas.is_empty() {
        format!("Rechazo: {}", motivo)
    } else {
        format!("{}\nRechazo: {}", solicitud.notas, motivo)
    };

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    state
        .db
        .execute(
            "UPDATE solicitudes SET estado = 'RECHAZADA', notas = ?1, actualizado_en = ?2 WHERE id = ?3",
            vec![DbVal::Text(nuevas_notas), DbVal::Text(now), DbVal::Int(id)],
        )
        .await?;

    Ok(Json(cargar_solicitud_por_id(&state.db, id).await?))
}

pub async fn eliminar_solicitud(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, AppError> {
    let _ = cargar_solicitud_por_id(&state.db, id).await?;
    state
        .db
        .execute("DELETE FROM solicitudes WHERE id = ?1", vec![DbVal::Int(id)])
        .await?;
    Ok(Json(json!({ "ok": true, "id": id })))
}
