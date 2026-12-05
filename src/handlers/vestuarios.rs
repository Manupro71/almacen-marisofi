use crate::db::AppState;
use crate::error::AppError;
use crate::models::{
    ActualizarVestuario, AjusteRapido, CrearVestuario, FiltroVestuarios, Vestuario,
};
use axum::{
    extract::{Multipart, Path, Query, State},
    http::StatusCode,
    Json,
};
use chrono::Local;
use rusqlite::{params, Row};
use serde_json::{json, Value};
use uuid::Uuid;

pub fn map_vestuario(row: &Row<'_>) -> rusqlite::Result<Vestuario> {
    Ok(Vestuario {
        id: row.get(0)?,
        codigo: row.get(1)?,
        nombre: row.get(2)?,
        categoria: row.get(3)?,
        talla: row.get(4)?,
        color: row.get(5)?,
        precio_alquiler: row.get(6)?,
        deposito: row.get(7)?,
        stock_total: row.get(8)?,
        stock_disponible: row.get(9)?,
        descripcion: row.get(10)?,
        imagen_url: row.get(11)?,
        creado_en: row.get(12)?,
        actualizado_en: row.get(13)?,
    })
}

pub async fn listar_vestuarios(
    State(state): State<AppState>,
    Query(filtro): Query<FiltroVestuarios>,
) -> Result<Json<Vec<Vestuario>>, AppError> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    let mut sql = String::from(
        "SELECT id, codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
                stock_total, stock_disponible, descripcion, imagen_url, creado_en, actualizado_en
         FROM vestuarios WHERE 1=1",
    );
    let mut values: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

    if let Some(q) = filtro.q.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let pattern = format!("%{}%", q);
        sql.push_str(" AND (nombre LIKE ? OR codigo LIKE ? OR categoria LIKE ? OR color LIKE ? OR descripcion LIKE ?)");
        for _ in 0..5 {
            values.push(Box::new(pattern.clone()));
        }
    }

    if let Some(cat) = filtro
        .categoria
        .as_ref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "Todas")
    {
        sql.push_str(" AND categoria = ?");
        values.push(Box::new(cat.to_string()));
    }

    if let Some(talla) = filtro
        .talla
        .as_ref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "Todas")
    {
        sql.push_str(" AND talla = ?");
        values.push(Box::new(talla.to_string()));
    }

    if filtro.solo_disponibles.unwrap_or(false) {
        sql.push_str(" AND stock_disponible > 0");
    }

    sql.push_str(" ORDER BY actualizado_en DESC, id DESC");

    let params_refs: Vec<&dyn rusqlite::ToSql> = values.iter().map(|v| v.as_ref()).collect();
    let mut stmt = conn.prepare(&sql)?;
    let items = stmt
        .query_map(params_refs.as_slice(), map_vestuario)?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Json(items))
}

pub async fn obtener_vestuario(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Vestuario>, AppError> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    let v = conn.query_row(
        "SELECT id, codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
                stock_total, stock_disponible, descripcion, imagen_url, creado_en, actualizado_en
         FROM vestuarios WHERE id = ?1",
        params![id],
        map_vestuario,
    )?;

    Ok(Json(v))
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

    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    let codigo = match payload.codigo.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(c) => c.to_uppercase(),
        None => {
            let next_id: i64 = conn
                .query_row("SELECT COALESCE(MAX(id), 0) + 1 FROM vestuarios", [], |r| r.get(0))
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

    conn.execute(
        "INSERT INTO vestuarios (
            codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
            stock_total, stock_disponible, descripcion, imagen_url, creado_en, actualizado_en
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            codigo,
            nombre,
            categoria,
            talla,
            payload.color.trim(),
            payload.precio_alquiler,
            payload.deposito,
            payload.stock_total,
            payload.stock_total,
            payload.descripcion.trim(),
            payload.imagen_url,
            now,
            now
        ],
    )?;

    let id = conn.last_insert_rowid();
    let created = conn.query_row(
        "SELECT id, codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
                stock_total, stock_disponible, descripcion, imagen_url, creado_en, actualizado_en
         FROM vestuarios WHERE id = ?1",
        params![id],
        map_vestuario,
    )?;

    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn actualizar_vestuario(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<ActualizarVestuario>,
) -> Result<Json<Vestuario>, AppError> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    let actual = conn.query_row(
        "SELECT id, codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
                stock_total, stock_disponible, descripcion, imagen_url, creado_en, actualizado_en
         FROM vestuarios WHERE id = ?1",
        params![id],
        map_vestuario,
    )?;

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

    conn.execute(
        "UPDATE vestuarios
         SET codigo = ?1, nombre = ?2, categoria = ?3, talla = ?4, color = ?5,
             precio_alquiler = ?6, deposito = ?7, stock_total = ?8, stock_disponible = ?9,
             descripcion = ?10, imagen_url = ?11, actualizado_en = ?12
         WHERE id = ?13",
        params![
            codigo,
            nombre,
            categoria,
            talla,
            color,
            precio_alquiler,
            deposito,
            stock_total,
            stock_disponible,
            descripcion,
            imagen_url,
            now,
            id
        ],
    )?;

    let updated = conn.query_row(
        "SELECT id, codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
                stock_total, stock_disponible, descripcion, imagen_url, creado_en, actualizado_en
         FROM vestuarios WHERE id = ?1",
        params![id],
        map_vestuario,
    )?;

    Ok(Json(updated))
}

pub async fn ajuste_rapido(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<AjusteRapido>,
) -> Result<Json<Vestuario>, AppError> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    let actual = conn.query_row(
        "SELECT id, codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
                stock_total, stock_disponible, descripcion, imagen_url, creado_en, actualizado_en
         FROM vestuarios WHERE id = ?1",
        params![id],
        map_vestuario,
    )?;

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
    conn.execute(
        "UPDATE vestuarios
         SET precio_alquiler = ?1, stock_total = ?2, stock_disponible = ?3, actualizado_en = ?4
         WHERE id = ?5",
        params![nuevo_precio, nuevo_total, nuevo_disponible, now, id],
    )?;

    let updated = conn.query_row(
        "SELECT id, codigo, nombre, categoria, talla, color, precio_alquiler, deposito,
                stock_total, stock_disponible, descripcion, imagen_url, creado_en, actualizado_en
         FROM vestuarios WHERE id = ?1",
        params![id],
        map_vestuario,
    )?;

    Ok(Json(updated))
}

pub async fn eliminar_vestuario(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, AppError> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    let active_rentals: i64 = conn.query_row(
        "SELECT COUNT(*) FROM factura_items fi
         JOIN facturas f ON f.id = fi.factura_id
         WHERE fi.vestuario_id = ?1 AND f.estado = 'ACTIVO'",
        params![id],
        |row| row.get(0),
    )?;

    if active_rentals > 0 {
        return Err(AppError::Conflict(format!(
            "No se puede eliminar: este vestuario tiene {} alquiler(es) activo(s) pendiente(s) de devolución",
            active_rentals
        )));
    }

    let affected = conn.execute("DELETE FROM vestuarios WHERE id = ?1", params![id])?;
    if affected == 0 {
        return Err(AppError::NotFound("Vestuario no encontrado".to_string()));
    }

    Ok(Json(json!({
        "ok": true,
        "mensaje": "Vestuario eliminado correctamente"
    })))
}

pub async fn subir_imagen(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> Result<Json<Value>, AppError> {
    std::fs::create_dir_all(&state.uploads_dir)
        .map_err(|e| AppError::Internal(format!("No se pudo crear carpeta de imágenes: {}", e)))?;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Error leyendo archivo: {}", e)))?
    {
        let content_type = field.content_type().unwrap_or("").to_string();
        let ext = match content_type.as_str() {
            "image/jpeg" | "image/jpg" => "jpg",
            "image/png" => "png",
            "image/webp" => "webp",
            "image/gif" => "gif",
            _ => continue,
        };

        let bytes = field
            .bytes()
            .await
            .map_err(|e| AppError::BadRequest(format!("Error leyendo bytes de imagen: {}", e)))?;

        if bytes.len() > 8 * 1024 * 1024 {
            return Err(AppError::BadRequest(
                "La imagen supera el límite máximo de 8 MB".to_string(),
            ));
        }

        let filename = format!("{}.{}", Uuid::new_v4(), ext);
        let filepath = state.uploads_dir.join(&filename);
        std::fs::write(&filepath, &bytes)
            .map_err(|e| AppError::Internal(format!("No se pudo guardar la imagen: {}", e)))?;

        return Ok(Json(json!({
            "url": format!("/uploads/{}", filename)
        })));
    }

    Err(AppError::BadRequest(
        "No se recibió una imagen válida (JPG, PNG, WEBP o GIF)".to_string(),
    ))
}
