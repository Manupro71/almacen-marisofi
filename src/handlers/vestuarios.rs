use crate::db::{AppState, DbBackend, DbRow, DbVal};
use crate::error::AppError;
use crate::models::{
    ActualizarVestuario, AjusteRapido, CrearVestuario, FiltroVestuarios, Vestuario,
};
use axum::{
    extract::{Multipart, Path, Query, State},
    http::StatusCode,
    Json,
};
use base64::Engine as _;
use chrono::Local;
use serde_json::{json, Value};

pub fn map_vestuario(row: &DbRow) -> Result<Vestuario, AppError> {
    Ok(Vestuario {
        id: row.i64(0)?,
        codigo: row.string(1)?,
        nombre: row.string(2)?,
        categoria: row.string(3)?,
        talla: row.string(4)?,
        color: row.string(5)?,
        precio_alquiler: row.f64(6)?,
        deposito: row.f64(7)?,
        stock_total: row.i64(8)?,
        stock_disponible: row.i64(9)?,
        descripcion: row.string(10)?,
        imagen_url: row.opt_string(11)?,
        creado_en: row.string(12)?,
        actualizado_en: row.string(13)?,
    })
}

async fn fetch_vestuario_by_id(db: &DbBackend, id: i64) -> Result<Vestuario, AppError> {
    let row = db
        .query_opt(
            "SELECT id, codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
                    stock_total, stock_disponible, descripcion, imagen_url, creado_en, actualizado_en
             FROM vestuarios WHERE id = ?1",
            vec![DbVal::Int(id)],
        )
        .await?
        .ok_or_else(|| AppError::NotFound("Vestuario no encontrado".to_string()))?;

    map_vestuario(&row)
}

pub async fn listar_vestuarios(
    State(state): State<AppState>,
    Query(filtro): Query<FiltroVestuarios>,
) -> Result<Json<Vec<Vestuario>>, AppError> {
    let mut sql = String::from(
        "SELECT id, codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
                stock_total, stock_disponible, descripcion, imagen_url, creado_en, actualizado_en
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

    sql.push_str(" ORDER BY actualizado_en DESC, id DESC");

    let rows = state.db.query_all(&sql, values).await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(map_vestuario(row)?);
    }

    Ok(Json(items))
}

pub async fn obtener_vestuario(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Vestuario>, AppError> {
    Ok(Json(fetch_vestuario_by_id(&state.db, id).await?))
}

pub async fn crear_vestuario(
    State(state): State<AppState>,
    Json(payload): Json<CrearVestuario>,
) -> Result<(StatusCode, Json<Vestuario>), AppError> {
    let nombre = payload.nombre.trim().to_string();
    if nombre.is_empty() {
        return Err(AppError::BadRequest(
            "El nombre del vestuario es obligatorio".to_string(),
        ));
    }
    if payload.precio_alquiler < 0.0 || payload.deposito < 0.0 {
        return Err(AppError::BadRequest(
            "El precio y depósito no pueden ser negativos".to_string(),
        ));
    }
    if payload.stock_total < 0 {
        return Err(AppError::BadRequest(
            "El stock inicial no puede ser negativo".to_string(),
        ));
    }

    let codigo = match payload
        .codigo
        .as_ref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        Some(c) => c.to_uppercase(),
        None => {
            let next_id = state
                .db
                .query_opt("SELECT COALESCE(MAX(id), 0) + 1 FROM vestuarios", vec![])
                .await?
                .map(|r| r.i64(0))
                .transpose()?
                .unwrap_or(1);
            format!("VES-{:04}", next_id)
        }
    };

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let categoria = if payload.categoria.trim().is_empty() {
        "General".to_string()
    } else {
        payload.categoria.trim().to_string()
    };
    let talla = if payload.talla.trim().is_empty() {
        "Única".to_string()
    } else {
        payload.talla.trim().to_string()
    };

    state
        .db
        .execute(
            "INSERT INTO vestuarios (
                codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
                stock_total, stock_disponible, descripcion, imagen_url, creado_en, actualizado_en
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            vec![
                DbVal::Text(codigo.clone()),
                DbVal::Text(nombre),
                DbVal::Text(categoria),
                DbVal::Text(talla),
                DbVal::Text(payload.color.trim().to_string()),
                DbVal::Float(payload.precio_alquiler),
                DbVal::Float(payload.deposito),
                DbVal::Int(payload.stock_total),
                DbVal::Int(payload.stock_total),
                DbVal::Text(payload.descripcion.trim().to_string()),
                DbVal::from(payload.imagen_url),
                DbVal::Text(now.clone()),
                DbVal::Text(now),
            ],
        )
        .await?;

    let row = state
        .db
        .query_opt(
            "SELECT id, codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
                    stock_total, stock_disponible, descripcion, imagen_url, creado_en, actualizado_en
             FROM vestuarios WHERE codigo = ?1",
            vec![DbVal::Text(codigo)],
        )
        .await?
        .ok_or_else(|| AppError::Internal("No se pudo leer el vestuario recién creado".to_string()))?;

    Ok((StatusCode::CREATED, Json(map_vestuario(&row)?)))
}

pub async fn actualizar_vestuario(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<ActualizarVestuario>,
) -> Result<Json<Vestuario>, AppError> {
    let actual = fetch_vestuario_by_id(&state.db, id).await?;
    let en_alquiler = (actual.stock_total - actual.stock_disponible).max(0);

    let codigo = payload
        .codigo
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_uppercase)
        .unwrap_or(actual.codigo);
    let nombre = payload
        .nombre
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(actual.nombre);
    let categoria = payload
        .categoria
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(actual.categoria);
    let talla = payload
        .talla
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(actual.talla);
    let color = payload
        .color
        .as_deref()
        .map(str::trim)
        .map(str::to_string)
        .unwrap_or(actual.color);
    let precio_alquiler = payload.precio_alquiler.unwrap_or(actual.precio_alquiler);
    let deposito = payload.deposito.unwrap_or(actual.deposito);

    if precio_alquiler < 0.0 || deposito < 0.0 {
        return Err(AppError::BadRequest(
            "El precio y depósito no pueden ser negativos".to_string(),
        ));
    }

    let (stock_total, stock_disponible) = match (payload.stock_total, payload.stock_disponible) {
        (Some(st), Some(sd)) => {
            if st < 0 || sd < 0 || sd > st {
                return Err(AppError::BadRequest(
                    "Stock inválido: el disponible debe estar entre 0 y el stock total".to_string(),
                ));
            }
            (st, sd)
        }
        (Some(st), None) => {
            if st < en_alquiler {
                return Err(AppError::BadRequest(format!(
                    "No puede reducir el stock total a {} porque hay {} unidades alquiladas actualmente",
                    st, en_alquiler
                )));
            }
            (st, st - en_alquiler)
        }
        (None, Some(sd)) => {
            if sd < 0 {
                return Err(AppError::BadRequest(
                    "El stock disponible no puede ser negativo".to_string(),
                ));
            }
            (sd + en_alquiler, sd)
        }
        (None, None) => (actual.stock_total, actual.stock_disponible),
    };

    let descripcion = payload
        .descripcion
        .as_deref()
        .map(str::trim)
        .map(str::to_string)
        .unwrap_or(actual.descripcion);

    let imagen_url = match payload.imagen_url {
        Some(url) if url.trim().is_empty() => None,
        Some(url) => Some(url),
        None => actual.imagen_url,
    };

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    state
        .db
        .execute(
            "UPDATE vestuarios
             SET codigo = ?1, nombre = ?2, categoria = ?3, talla = ?4, color = ?5,
                 precio_alquiler = ?6, deposito = ?7, stock_total = ?8, stock_disponible = ?9,
                 descripcion = ?10, imagen_url = ?11, actualizado_en = ?12
             WHERE id = ?13",
            vec![
                DbVal::Text(codigo),
                DbVal::Text(nombre),
                DbVal::Text(categoria),
                DbVal::Text(talla),
                DbVal::Text(color),
                DbVal::Float(precio_alquiler),
                DbVal::Float(deposito),
                DbVal::Int(stock_total),
                DbVal::Int(stock_disponible),
                DbVal::Text(descripcion),
                DbVal::from(imagen_url),
                DbVal::Text(now),
                DbVal::Int(id),
            ],
        )
        .await?;

    Ok(Json(fetch_vestuario_by_id(&state.db, id).await?))
}

pub async fn ajuste_rapido(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<AjusteRapido>,
) -> Result<Json<Vestuario>, AppError> {
    let actual = fetch_vestuario_by_id(&state.db, id).await?;
    let en_alquiler = (actual.stock_total - actual.stock_disponible).max(0);
    let mut nuevo_disponible = actual.stock_disponible;
    let mut nuevo_total = actual.stock_total;
    let mut nuevo_precio = actual.precio_alquiler;

    if let Some(delta) = payload.delta_stock {
        nuevo_disponible += delta;
        nuevo_total += delta;
        if nuevo_disponible < 0 || nuevo_total < en_alquiler {
            return Err(AppError::BadRequest(
                "No hay suficiente stock disponible para reducir esa cantidad".to_string(),
            ));
        }
    }

    if let Some(sd) = payload.nuevo_stock_disponible {
        if sd < 0 {
            return Err(AppError::BadRequest(
                "El stock disponible no puede ser negativo".to_string(),
            ));
        }
        nuevo_disponible = sd;
        nuevo_total = sd + en_alquiler;
    }

    if let Some(precio) = payload.nuevo_precio {
        if precio < 0.0 {
            return Err(AppError::BadRequest(
                "El precio no puede ser negativo".to_string(),
            ));
        }
        nuevo_precio = precio;
    }

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    state
        .db
        .execute(
            "UPDATE vestuarios
             SET precio_alquiler = ?1, stock_total = ?2, stock_disponible = ?3, actualizado_en = ?4
             WHERE id = ?5",
            vec![
                DbVal::Float(nuevo_precio),
                DbVal::Int(nuevo_total),
                DbVal::Int(nuevo_disponible),
                DbVal::Text(now),
                DbVal::Int(id),
            ],
        )
        .await?;

    Ok(Json(fetch_vestuario_by_id(&state.db, id).await?))
}

pub async fn eliminar_vestuario(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, AppError> {
    let active_rentals = state
        .db
        .query_opt(
            "SELECT COUNT(*) FROM factura_items fi
             JOIN facturas f ON f.id = fi.factura_id
             WHERE fi.vestuario_id = ?1 AND f.estado = 'ACTIVO'",
            vec![DbVal::Int(id)],
        )
        .await?
        .map(|r| r.i64(0))
        .transpose()?
        .unwrap_or(0);

    if active_rentals > 0 {
        return Err(AppError::Conflict(format!(
            "No se puede eliminar: este vestuario tiene {} alquiler(es) activo(s) pendiente(s) de devolución",
            active_rentals
        )));
    }

    let affected = state
        .db
        .execute("DELETE FROM vestuarios WHERE id = ?1", vec![DbVal::Int(id)])
        .await?;
    if affected == 0 {
        return Err(AppError::NotFound("Vestuario no encontrado".to_string()));
    }

    Ok(Json(json!({
        "ok": true,
        "mensaje": "Vestuario eliminado correctamente"
    })))
}

/// Devuelve la imagen como Data URL persistente (funciona en Render + Turso sin perder fotos al reiniciar)
pub async fn subir_imagen(mut multipart: Multipart) -> Result<Json<Value>, AppError> {
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Error leyendo archivo: {}", e)))?
    {
        let content_type = field.content_type().unwrap_or("").to_string();
        let mime = match content_type.as_str() {
            "image/jpeg" | "image/jpg" => "image/jpeg",
            "image/png" => "image/png",
            "image/webp" => "image/webp",
            "image/gif" => "image/gif",
            _ => continue,
        };

        let bytes = field
            .bytes()
            .await
            .map_err(|e| AppError::BadRequest(format!("Error leyendo bytes de imagen: {}", e)))?;

        if bytes.len() > 2 * 1024 * 1024 {
            return Err(AppError::BadRequest(
                "La imagen supera el límite de 2 MB".to_string(),
            ));
        }

        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let data_url = format!("data:{};base64,{}", mime, b64);

        return Ok(Json(json!({
            "url": data_url
        })));
    }

    Err(AppError::BadRequest(
        "No se recibió una imagen válida (JPG, PNG, WEBP o GIF)".to_string(),
    ))
}
