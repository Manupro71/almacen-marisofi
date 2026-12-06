use crate::alegra::{AlegraClient, AlegraDiagnostico};
use crate::db::{
    create_backup, get_alegra_credentials, get_configuracion_state, AppState, DbVal,
};
use crate::error::AppError;
use crate::handlers::facturas::cargar_factura_por_id;
use crate::handlers::vestuarios::map_vestuario;
use crate::models::{ConfiguracionAlmacen, ResumenDashboard};
use axum::{
    extract::State,
    http::header,
    response::IntoResponse,
    Json,
};
use chrono::Local;
use serde::Deserialize;
use serde_json::{json, Value};

pub async fn health() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "app": "Almacén Marisofi - Gestión de Inventarios",
        "version": env!("CARGO_PKG_VERSION")
    }))
}

pub async fn dashboard(
    State(state): State<AppState>,
) -> Result<Json<ResumenDashboard>, AppError> {
    let config = get_configuracion_state(&state).await?;
    let hoy = Local::now().format("%Y-%m-%d").to_string();
    let mes_prefijo = format!("{}%", Local::now().format("%Y-%m"));

    let inv_r = state
        .db
        .query_opt(
            "SELECT COUNT(*),
                    COALESCE(SUM(stock_total), 0),
                    COALESCE(SUM(stock_disponible), 0),
                    COALESCE(SUM(CASE WHEN stock_disponible <= 2 THEN 1 ELSE 0 END), 0)
             FROM vestuarios",
            vec![],
        )
        .await?
        .ok_or_else(|| AppError::Internal("Error consultando resumen de inventario".to_string()))?;

    let total_vestuarios = inv_r.i64(0)?;
    let total_unidades = inv_r.i64(1)?;
    let unidades_disponibles = inv_r.i64(2)?;
    let stock_bajo_count = inv_r.i64(3)?;
    let unidades_alquiladas = (total_unidades - unidades_disponibles).max(0);

    let alquileres_activos = state
        .db
        .query_opt("SELECT COUNT(*) FROM facturas WHERE estado = 'ACTIVO'", vec![])
        .await?
        .map(|r| r.i64(0))
        .transpose()?
        .unwrap_or(0);

    let alquileres_vencidos = state
        .db
        .query_opt(
            "SELECT COUNT(*) FROM facturas WHERE estado = 'ACTIVO' AND fecha_devolucion < ?1",
            vec![DbVal::Text(hoy.clone())],
        )
        .await?
        .map(|r| r.i64(0))
        .transpose()?
        .unwrap_or(0);

    let alquileres_vencen_hoy = state
        .db
        .query_opt(
            "SELECT COUNT(*) FROM facturas WHERE estado = 'ACTIVO' AND fecha_devolucion = ?1",
            vec![DbVal::Text(hoy.clone())],
        )
        .await?
        .map(|r| r.i64(0))
        .transpose()?
        .unwrap_or(0);

    let solicitudes_pendientes = state
        .db
        .query_opt(
            "SELECT COUNT(*) FROM solicitudes WHERE estado = 'PENDIENTE'",
            vec![],
        )
        .await?
        .map(|r| r.i64(0))
        .transpose()?
        .unwrap_or(0);

    let ingresos_hoy = state
        .db
        .query_opt(
            "SELECT COALESCE(SUM(total), 0.0) FROM facturas WHERE estado != 'ANULADO' AND fecha_alquiler = ?1",
            vec![DbVal::Text(hoy.clone())],
        )
        .await?
        .map(|r| r.f64(0))
        .transpose()?
        .unwrap_or(0.0);

    let ingresos_mes = state
        .db
        .query_opt(
            "SELECT COALESCE(SUM(total), 0.0) FROM facturas WHERE estado != 'ANULADO' AND fecha_alquiler LIKE ?1",
            vec![DbVal::Text(mes_prefijo)],
        )
        .await?
        .map(|r| r.f64(0))
        .transpose()?
        .unwrap_or(0.0);

    let vencidos_rows = state
        .db
        .query_all(
            "SELECT id FROM facturas WHERE estado = 'ACTIVO' AND fecha_devolucion <= ?1 ORDER BY fecha_devolucion ASC LIMIT 10",
            vec![DbVal::Text(hoy)],
        )
        .await?;
    let mut alertas_vencidos = Vec::with_capacity(vencidos_rows.len());
    for r in &vencidos_rows {
        let id = r.i64(0)?;
        alertas_vencidos.push(cargar_factura_por_id(&state.db, id).await?);
    }

    let stock_rows = state
        .db
        .query_all(
            "SELECT id, codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
                    stock_total, stock_disponible, descripcion, imagen_url, creado_en, actualizado_en
             FROM vestuarios WHERE stock_disponible <= 2 ORDER BY stock_disponible ASC, nombre ASC LIMIT 10",
            vec![],
        )
        .await?;
    let mut alertas_stock_bajo = Vec::with_capacity(stock_rows.len());
    for r in &stock_rows {
        alertas_stock_bajo.push(map_vestuario(r)?);
    }

    Ok(Json(ResumenDashboard {
        version: env!("CARGO_PKG_VERSION").to_string(),
        nombre_almacen: config.nombre_almacen,
        moneda: config.moneda,
        total_vestuarios,
        total_unidades,
        unidades_disponibles,
        unidades_alquiladas,
        stock_bajo_count,
        alquileres_activos,
        alquileres_vencidos,
        alquileres_vencen_hoy,
        solicitudes_pendientes,
        ingresos_hoy,
        ingresos_mes,
        alertas_vencidos,
        alertas_stock_bajo,
    }))
}

pub async fn obtener_configuracion(
    State(state): State<AppState>,
) -> Result<Json<ConfiguracionAlmacen>, AppError> {
    Ok(Json(get_configuracion_state(&state).await?))
}

pub async fn actualizar_configuracion(
    State(state): State<AppState>,
    Json(payload): Json<ConfiguracionAlmacen>,
) -> Result<Json<ConfiguracionAlmacen>, AppError> {
    let nombre = payload.nombre_almacen.trim();
    if nombre.is_empty() {
        return Err(AppError::BadRequest(
            "El nombre del almacén no puede estar vacío".to_string(),
        ));
    }

    let moneda = if payload.moneda.trim().is_empty() {
        "$".to_string()
    } else {
        payload.moneda.trim().to_string()
    };
    let prefijo = if payload.prefijo_factura.trim().is_empty() {
        "FAC".to_string()
    } else {
        payload.prefijo_factura.trim().to_string()
    };

    let nuevo_token = payload
        .alegra_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if let Some(tok) = nuevo_token {
        state
            .db
            .execute(
                "UPDATE configuracion
                 SET nombre_almacen = ?1, nit = ?2, telefono = ?3, direccion = ?4,
                     moneda = ?5, prefijo_factura = ?6, mensaje_pie = ?7,
                     nequi_numero = ?8, link_pago_base = ?9,
                     alegra_email = ?10, alegra_token = ?11, alegra_plantilla_id = ?12,
                     alegra_item_id = ?13, alegra_aplicar_iva = ?14, alegra_tax_id = ?15,
                     alegra_timbrar_dian = ?16, catalogo_activo = ?17, catalogo_mensaje = ?18,
                     whatsapp_tienda = ?19
                 WHERE id = 1",
                vec![
                    DbVal::Text(nombre.to_string()),
                    DbVal::Text(payload.nit.trim().to_string()),
                    DbVal::Text(payload.telefono.trim().to_string()),
                    DbVal::Text(payload.direccion.trim().to_string()),
                    DbVal::Text(moneda),
                    DbVal::Text(prefijo),
                    DbVal::Text(payload.mensaje_pie.trim().to_string()),
                    DbVal::Text(payload.nequi_numero.trim().to_string()),
                    DbVal::Text(payload.link_pago_base.trim().to_string()),
                    DbVal::Text(payload.alegra_email.trim().to_string()),
                    DbVal::Text(tok),
                    DbVal::Text(payload.alegra_plantilla_id.trim().to_string()),
                    DbVal::Text(payload.alegra_item_id.trim().to_string()),
                    DbVal::Int(if payload.alegra_aplicar_iva { 1 } else { 0 }),
                    DbVal::Text(payload.alegra_tax_id.trim().to_string()),
                    DbVal::Int(if payload.alegra_timbrar_dian { 1 } else { 0 }),
                    DbVal::Int(if payload.catalogo_activo { 1 } else { 0 }),
                    DbVal::Text(payload.catalogo_mensaje.trim().to_string()),
                    DbVal::Text(payload.whatsapp_tienda.trim().to_string()),
                ],
            )
            .await?;
    } else {
        state
            .db
            .execute(
                "UPDATE configuracion
                 SET nombre_almacen = ?1, nit = ?2, telefono = ?3, direccion = ?4,
                     moneda = ?5, prefijo_factura = ?6, mensaje_pie = ?7,
                     nequi_numero = ?8, link_pago_base = ?9,
                     alegra_email = ?10, alegra_plantilla_id = ?11,
                     alegra_item_id = ?12, alegra_aplicar_iva = ?13, alegra_tax_id = ?14,
                     alegra_timbrar_dian = ?15, catalogo_activo = ?16, catalogo_mensaje = ?17,
                     whatsapp_tienda = ?18
                 WHERE id = 1",
                vec![
                    DbVal::Text(nombre.to_string()),
                    DbVal::Text(payload.nit.trim().to_string()),
                    DbVal::Text(payload.telefono.trim().to_string()),
                    DbVal::Text(payload.direccion.trim().to_string()),
                    DbVal::Text(moneda),
                    DbVal::Text(prefijo),
                    DbVal::Text(payload.mensaje_pie.trim().to_string()),
                    DbVal::Text(payload.nequi_numero.trim().to_string()),
                    DbVal::Text(payload.link_pago_base.trim().to_string()),
                    DbVal::Text(payload.alegra_email.trim().to_string()),
                    DbVal::Text(payload.alegra_plantilla_id.trim().to_string()),
                    DbVal::Text(payload.alegra_item_id.trim().to_string()),
                    DbVal::Int(if payload.alegra_aplicar_iva { 1 } else { 0 }),
                    DbVal::Text(payload.alegra_tax_id.trim().to_string()),
                    DbVal::Int(if payload.alegra_timbrar_dian { 1 } else { 0 }),
                    DbVal::Int(if payload.catalogo_activo { 1 } else { 0 }),
                    DbVal::Text(payload.catalogo_mensaje.trim().to_string()),
                    DbVal::Text(payload.whatsapp_tienda.trim().to_string()),
                ],
            )
            .await?;
    }

    Ok(Json(get_configuracion_state(&state).await?))
}

#[derive(Debug, Deserialize, Default)]
pub struct ProbarAlegraRequest {
    pub email: Option<String>,
    pub token: Option<String>,
}

/// Prueba las credenciales de Alegra y devuelve empresa, plantillas DIAN, impuestos e ítems.
pub async fn probar_alegra(
    State(state): State<AppState>,
    payload: Option<Json<ProbarAlegraRequest>>,
) -> Result<Json<AlegraDiagnostico>, AppError> {
    let req = payload.map(|p| p.0).unwrap_or_default();
    let saved = get_alegra_credentials(&state).await?;

    let email = req
        .email
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| saved.as_ref().map(|(e, _)| e.clone()))
        .ok_or_else(|| {
            AppError::BadRequest(
                "Ingresa el correo de tu cuenta Alegra (o configura ALEGRA_EMAIL).".to_string(),
            )
        })?;

    let token = req
        .token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| saved.as_ref().map(|(_, t)| t.clone()))
        .ok_or_else(|| {
            AppError::BadRequest(
                "Ingresa tu Token API de Alegra (o configura ALEGRA_TOKEN).".to_string(),
            )
        })?;

    let client = AlegraClient::new(&email, &token, state.alegra_base_url.as_deref())
        .map_err(AppError::BadRequest)?;
    let diag = client.diagnosticar().await.map_err(AppError::BadRequest)?;
    Ok(Json(diag))
}

pub async fn generar_respaldo(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let backup_path = create_backup(&state).await?;
    let filename = backup_path
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_default();

    Ok(Json(json!({
        "ok": true,
        "archivo": filename,
        "ruta": backup_path.to_string_lossy().to_string(),
        "mensaje": format!("Respaldo creado correctamente: {}", filename)
    })))
}

pub async fn exportar_inventario_csv(
    State(state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let rows = state
        .db
        .query_all(
            "SELECT id, codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
                    stock_total, stock_disponible, descripcion, imagen_url, creado_en, actualizado_en
             FROM vestuarios ORDER BY nombre ASC",
            vec![],
        )
        .await?;

    let mut csv = String::from(
        "\u{FEFF}Codigo,Nombre,Categoria,Talla,Color,PrecioAlquiler,Deposito,StockTotal,StockDisponible,Descripcion\n",
    );
    for r in &rows {
        let v = map_vestuario(r)?;
        csv.push_str(&format!(
            "\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",{:.2},{:.2},{},{},\"{}\"\n",
            v.codigo.replace('"', "'"),
            v.nombre.replace('"', "'"),
            v.categoria.replace('"', "'"),
            v.talla.replace('"', "'"),
            v.color.replace('"', "'"),
            v.precio_alquiler,
            v.deposito,
            v.stock_total,
            v.stock_disponible,
            v.descripcion.replace('"', "'")
        ));
    }

    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"inventario_marisofi.csv\"",
            ),
        ],
        csv,
    ))
}
