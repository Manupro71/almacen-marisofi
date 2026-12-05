use crate::db::{get_configuracion, AppState};
use crate::error::AppError;
use crate::models::{CrearFactura, DevolverFacturaRequest, Factura, FacturaItem, FiltroFacturas};
use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse},
    Json,
};
use chrono::{Local, NaiveDate};
use rusqlite::{params, Connection};
use uuid::Uuid;

fn hoy_iso() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

pub fn cargar_factura_por_id(conn: &Connection, id: i64) -> Result<Factura, AppError> {
    let hoy = hoy_iso();
    let mut factura = conn.query_row(
        "SELECT id, numero_factura, codigo_verificacion, nombre_almacen, nit_almacen,
                telefono_almacen, direccion_almacen, cliente_nombre, cliente_telefono,
                cliente_documento, fecha_alquiler, fecha_devolucion, fecha_devuelto_real,
                estado, subtotal, descuento, deposito_total, total, notas, creado_en
         FROM facturas WHERE id = ?1",
        params![id],
        |row| {
            let estado: String = row.get(13)?;
            let fecha_devolucion: String = row.get(11)?;
            let esta_vencida = estado == "ACTIVO" && fecha_devolucion < hoy;
            Ok(Factura {
                id: row.get(0)?,
                numero_factura: row.get(1)?,
                codigo_verificacion: row.get(2)?,
                nombre_almacen: row.get(3)?,
                nit_almacen: row.get(4)?,
                telefono_almacen: row.get(5)?,
                direccion_almacen: row.get(6)?,
                cliente_nombre: row.get(7)?,
                cliente_telefono: row.get(8)?,
                cliente_documento: row.get(9)?,
                fecha_alquiler: row.get(10)?,
                fecha_devolucion,
                fecha_devuelto_real: row.get(12)?,
                estado,
                esta_vencida,
                subtotal: row.get(14)?,
                descuento: row.get(15)?,
                deposito_total: row.get(16)?,
                total: row.get(17)?,
                notas: row.get(18)?,
                creado_en: row.get(19)?,
                items: Vec::new(),
            })
        },
    )?;

    let mut stmt = conn.prepare(
        "SELECT id, factura_id, vestuario_id, codigo_vestuario, nombre_vestuario,
                talla, categoria, cantidad, precio_unitario, subtotal
         FROM factura_items WHERE factura_id = ?1 ORDER BY id ASC",
    )?;
    factura.items = stmt
        .query_map(params![id], |row| {
            Ok(FacturaItem {
                id: row.get(0)?,
                factura_id: row.get(1)?,
                vestuario_id: row.get(2)?,
                codigo_vestuario: row.get(3)?,
                nombre_vestuario: row.get(4)?,
                talla: row.get(5)?,
                categoria: row.get(6)?,
                cantidad: row.get(7)?,
                precio_unitario: row.get(8)?,
                subtotal: row.get(9)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(factura)
}

pub async fn listar_facturas(
    State(state): State<AppState>,
    Query(filtro): Query<FiltroFacturas>,
) -> Result<Json<Vec<Factura>>, AppError> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    let hoy = hoy_iso();
    let mut sql = String::from("SELECT id FROM facturas WHERE 1=1");
    let mut values: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

    if let Some(q) = filtro.q.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let pattern = format!("%{}%", q);
        sql.push_str(
            " AND (numero_factura LIKE ? OR cliente_nombre LIKE ? OR cliente_telefono LIKE ? OR cliente_documento LIKE ?
                   OR EXISTS (SELECT 1 FROM factura_items fi WHERE fi.factura_id = facturas.id AND fi.nombre_vestuario LIKE ?))",
        );
        for _ in 0..5 {
            values.push(Box::new(pattern.clone()));
        }
    }

    if let Some(estado) = filtro
        .estado
        .as_ref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "TODOS")
    {
        if estado == "VENCIDO" {
            sql.push_str(" AND estado = 'ACTIVO' AND fecha_devolucion < ?");
            values.push(Box::new(hoy));
        } else {
            sql.push_str(" AND estado = ?");
            values.push(Box::new(estado.to_string()));
        }
    }

    sql.push_str(" ORDER BY id DESC");

    let params_refs: Vec<&dyn rusqlite::ToSql> = values.iter().map(|v| v.as_ref()).collect();
    let mut stmt = conn.prepare(&sql)?;
    let ids = stmt
        .query_map(params_refs.as_slice(), |row| row.get::<_, i64>(0))?
        .collect::<Result<Vec<_>, _>>()?;

    let mut facturas = Vec::with_capacity(ids.len());
    for id in ids {
        facturas.push(cargar_factura_por_id(&conn, id)?);
    }

    Ok(Json(facturas))
}

pub async fn obtener_factura(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Factura>, AppError> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    Ok(Json(cargar_factura_por_id(&conn, id)?))
}

pub async fn crear_factura(
    State(state): State<AppState>,
    Json(payload): Json<CrearFactura>,
) -> Result<(StatusCode, Json<Factura>), AppError> {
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

    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    let config = get_configuracion(&conn)?;
    let tx = conn.transaction()?;

    // Validar y acumular ítems (por si repiten vestuario_id en la misma solicitud)
    let mut detalles_validados = Vec::new();
    let mut subtotal_general = 0.0_f64;
    let mut deposito_sugerido = 0.0_f64;

    for item in &payload.items {
        if item.cantidad <= 0 {
            return Err(AppError::BadRequest(
                "La cantidad de cada vestuario debe ser mayor a 0".to_string(),
            ));
        }

        let (codigo, nombre, talla, categoria, precio_base, deposito_unit, stock_disp): (
            String,
            String,
            String,
            String,
            f64,
            f64,
            i64,
        ) = tx
            .query_row(
                "SELECT codigo, nombre, talla, categoria, precio_alquiler, deposito, stock_disponible
                 FROM vestuarios WHERE id = ?1",
                params![item.vestuario_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                },
            )
            .map_err(|_| {
                AppError::NotFound(format!("Vestuario ID {} no encontrado", item.vestuario_id))
            })?;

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

        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        tx.execute(
            "UPDATE vestuarios SET stock_disponible = stock_disponible - ?1, actualizado_en = ?2 WHERE id = ?3",
            params![item.cantidad, now, item.vestuario_id],
        )?;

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

    let deposito_total = payload.deposito_total.unwrap_or(deposito_sugerido).max(0.0);
    let total = (subtotal_general - payload.descuento).max(0.0);

    let next_num: i64 = tx
        .query_row("SELECT COALESCE(MAX(id), 0) + 1 FROM facturas", [], |r| r.get(0))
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
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    tx.execute(
        "INSERT INTO facturas (
            numero_factura, codigo_verificacion, nombre_almacen, nit_almacen,
            telefono_almacen, direccion_almacen, cliente_nombre, cliente_telefono,
            cliente_documento, fecha_alquiler, fecha_devolucion, estado,
            subtotal, descuento, deposito_total, total, notas, creado_en
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'ACTIVO', ?12, ?13, ?14, ?15, ?16, ?17)",
        params![
            numero_factura,
            codigo_verificacion,
            config.nombre_almacen,
            config.nit,
            config.telefono,
            config.direccion,
            cliente_nombre,
            payload.cliente_telefono.trim(),
            payload.cliente_documento.trim(),
            fecha_alquiler,
            fecha_devolucion,
            subtotal_general,
            payload.descuento,
            deposito_total,
            total,
            payload.notas.trim(),
            now
        ],
    )?;

    let factura_id = tx.last_insert_rowid();

    for (vid, codigo, nombre, talla, categoria, cantidad, precio_unit, sub) in detalles_validados {
        tx.execute(
            "INSERT INTO factura_items (
                factura_id, vestuario_id, codigo_vestuario, nombre_vestuario,
                talla, categoria, cantidad, precio_unitario, subtotal
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![factura_id, vid, codigo, nombre, talla, categoria, cantidad, precio_unit, sub],
        )?;
    }

    tx.commit()?;

    let factura = cargar_factura_por_id(&conn, factura_id)?;
    Ok((StatusCode::CREATED, Json(factura)))
}

pub async fn devolver_factura(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    payload: Option<Json<DevolverFacturaRequest>>,
) -> Result<Json<Factura>, AppError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    let factura = cargar_factura_por_id(&conn, id)?;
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

    let tx = conn.transaction()?;

    for item in &factura.items {
        if let Some(vid) = item.vestuario_id {
            tx.execute(
                "UPDATE vestuarios
                 SET stock_disponible = MIN(stock_total, stock_disponible + ?1), actualizado_en = ?2
                 WHERE id = ?3",
                params![item.cantidad, now, vid],
            )?;
        }
    }

    tx.execute(
        "UPDATE facturas SET estado = 'DEVUELTO', fecha_devuelto_real = ?1, notas = ?2 WHERE id = ?3",
        params![now, nuevas_notas, id],
    )?;

    tx.commit()?;

    Ok(Json(cargar_factura_por_id(&conn, id)?))
}

pub async fn anular_factura(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Factura>, AppError> {
    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    let factura = cargar_factura_por_id(&conn, id)?;
    if factura.estado == "ANULADO" {
        return Err(AppError::Conflict("Esta factura ya está anulada".to_string()));
    }

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let tx = conn.transaction()?;

    // Si estaba activa, devolvemos las unidades al stock disponible
    if factura.estado == "ACTIVO" {
        for item in &factura.items {
            if let Some(vid) = item.vestuario_id {
                tx.execute(
                    "UPDATE vestuarios
                     SET stock_disponible = MIN(stock_total, stock_disponible + ?1), actualizado_en = ?2
                     WHERE id = ?3",
                    params![item.cantidad, now, vid],
                )?;
            }
        }
    }

    tx.execute(
        "UPDATE facturas SET estado = 'ANULADO' WHERE id = ?1",
        params![id],
    )?;

    tx.commit()?;

    Ok(Json(cargar_factura_por_id(&conn, id)?))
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
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    let factura = cargar_factura_por_id(&conn, id)?;
    let config = get_configuracion(&conn)?;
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
  :root {{ --primary: #7c1d43; --accent: #c59b43; --text: #1f1a1d; --muted: #6b5f66; --bg: #f8f5f6; }}
  * {{ box-sizing: border-box; }}
  body {{ font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; margin: 0; padding: 16px; background: var(--bg); color: var(--text); }}
  .invoice {{ max-width: 680px; margin: 0 auto; background: #fff; border-radius: 16px; overflow: hidden; box-shadow: 0 10px 30px rgba(0,0,0,0.08); }}
  .header {{ background: linear-gradient(135deg, #7c1d43 0%, #4d102a 100%); color: #fff; padding: 24px; display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; flex-wrap: wrap; }}
  .brand h1 {{ margin: 0; font-size: 24px; letter-spacing: -0.02em; }}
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
  .box.highlight {{ border-color: #e6c6cf; background: #fff5f7; }}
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
      </div>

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
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;

    let mut stmt = conn.prepare("SELECT id FROM facturas ORDER BY id DESC")?;
    let ids = stmt
        .query_map([], |r| r.get::<_, i64>(0))?
        .collect::<Result<Vec<_>, _>>()?;

    let mut csv = String::from(
        "\u{FEFF}NumeroFactura,Almacen,Cliente,Telefono,FechaAlquiler,FechaDevolucion,Estado,Vestuarios,Total,Deposito\n",
    );

    for id in ids {
        let f = cargar_factura_por_id(&conn, id)?;
        let items_str = f
            .items
            .iter()
            .map(|i| format!("{} x{}", i.nombre_vestuario.replace('"', "'"), i.cantidad))
            .collect::<Vec<_>>()
            .join(" | ");
        csv.push_str(&format!(
            "\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",{:.2},{:.2}\n",
            f.numero_factura,
            f.nombre_almacen.replace('"', "'"),
            f.cliente_nombre.replace('"', "'"),
            f.cliente_telefono.replace('"', "'"),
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
