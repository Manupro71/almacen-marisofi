use crate::db::{create_backup, get_configuracion, AppState};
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
use rusqlite::params;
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
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    let config = get_configuracion(&conn)?;
    let hoy = Local::now().format("%Y-%m-%d").to_string();
    let mes_prefijo = Local::now().format("%Y-%m").to_string();

    let (total_vestuarios, total_unidades, unidades_disponibles, stock_bajo_count): (
        i64,
        i64,
        i64,
        i64,
    ) = conn.query_row(
        "SELECT COUNT(*),
                COALESCE(SUM(stock_total), 0),
                COALESCE(SUM(stock_disponible), 0),
                COALESCE(SUM(CASE WHEN stock_disponible <= 2 THEN 1 ELSE 0 END), 0)
         FROM vestuarios",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;

    let unidades_alquiladas = (total_unidades - unidades_disponibles).max(0);

    let alquileres_activos: i64 = conn.query_row(
        "SELECT COUNT(*) FROM facturas WHERE estado = 'ACTIVO'",
        [],
        |r| r.get(0),
    )?;

    let alquileres_vencidos: i64 = conn.query_row(
        "SELECT COUNT(*) FROM facturas WHERE estado = 'ACTIVO' AND fecha_devolucion < ?1",
        params![hoy],
        |r| r.get(0),
    )?;

    let alquileres_vencen_hoy: i64 = conn.query_row(
        "SELECT COUNT(*) FROM facturas WHERE estado = 'ACTIVO' AND fecha_devolucion = ?1",
        params![hoy],
        |r| r.get(0),
    )?;

    let ingresos_hoy: f64 = conn.query_row(
        "SELECT COALESCE(SUM(total), 0.0) FROM facturas WHERE estado != 'ANULADO' AND fecha_alquiler = ?1",
        params![hoy],
        |r| r.get(0),
    )?;

    let ingresos_mes: f64 = conn.query_row(
        "SELECT COALESCE(SUM(total), 0.0) FROM facturas WHERE estado != 'ANULADO' AND fecha_alquiler LIKE ?1",
        params![format!("{}%", mes_prefijo)],
        |r| r.get(0),
    )?;

    let mut stmt_vencidos = conn.prepare(
        "SELECT id FROM facturas WHERE estado = 'ACTIVO' AND fecha_devolucion <= ?1 ORDER BY fecha_devolucion ASC LIMIT 10",
    )?;
    let vencidos_ids = stmt_vencidos
        .query_map(params![hoy], |r| r.get::<_, i64>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut alertas_vencidos = Vec::new();
    for id in vencidos_ids {
        alertas_vencidos.push(cargar_factura_por_id(&conn, id)?);
    }

    let mut stmt_stock = conn.prepare(
        "SELECT id, codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
                stock_total, stock_disponible, descripcion, imagen_url, creado_en, actualizado_en
         FROM vestuarios WHERE stock_disponible <= 2 ORDER BY stock_disponible ASC, nombre ASC LIMIT 10",
    )?;
    let alertas_stock_bajo = stmt_stock
        .query_map([], map_vestuario)?
        .collect::<Result<Vec<_>, _>>()?;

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
        ingresos_hoy,
        ingresos_mes,
        alertas_vencidos,
        alertas_stock_bajo,
    }))
}

pub async fn obtener_configuracion(
    State(state): State<AppState>,
) -> Result<Json<ConfiguracionAlmacen>, AppError> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    Ok(Json(get_configuracion(&conn)?))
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

    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    conn.execute(
        "UPDATE configuracion
         SET nombre_almacen = ?1, nit = ?2, telefono = ?3, direccion = ?4,
             moneda = ?5, prefijo_factura = ?6, mensaje_pie = ?7
         WHERE id = 1",
        params![
            nombre,
            payload.nit.trim(),
            payload.telefono.trim(),
            payload.direccion.trim(),
            if payload.moneda.trim().is_empty() { "$" } else { payload.moneda.trim() },
            if payload.prefijo_factura.trim().is_empty() { "FAC" } else { payload.prefijo_factura.trim() },
            payload.mensaje_pie.trim()
        ],
    )?;

    Ok(Json(get_configuracion(&conn)?))
}

pub async fn generar_respaldo(
    State(state): State<AppState>,
) -> Result<Json<Value>, AppError> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    let backup_path = create_backup(&conn, &state.backups_dir)?;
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
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    let mut stmt = conn.prepare(
        "SELECT id, codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
                stock_total, stock_disponible, descripcion, imagen_url, creado_en, actualizado_en
         FROM vestuarios ORDER BY nombre ASC",
    )?;
    let items = stmt
        .query_map([], map_vestuario)?
        .collect::<Result<Vec<_>, _>>()?;

    let mut csv = String::from(
        "\u{FEFF}Codigo,Nombre,Categoria,Talla,Color,PrecioAlquiler,Deposito,StockTotal,StockDisponible,Descripcion\n",
    );
    for v in items {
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
