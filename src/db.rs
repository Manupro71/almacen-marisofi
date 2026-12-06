use crate::error::AppError;
use crate::models::ConfiguracionAlmacen;
use chrono::Local;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct AuthConfig {
    pub enabled: bool,
    pub username: String,
    pub password: String,
    pub session_token: String,
}

#[derive(Clone, Debug)]
pub enum DbVal {
    Null,
    Int(i64),
    Float(f64),
    Text(String),
}

impl From<i64> for DbVal {
    fn from(v: i64) -> Self {
        DbVal::Int(v)
    }
}
impl From<f64> for DbVal {
    fn from(v: f64) -> Self {
        DbVal::Float(v)
    }
}
impl From<String> for DbVal {
    fn from(v: String) -> Self {
        DbVal::Text(v)
    }
}
impl From<&str> for DbVal {
    fn from(v: &str) -> Self {
        DbVal::Text(v.to_string())
    }
}
impl From<Option<String>> for DbVal {
    fn from(v: Option<String>) -> Self {
        match v {
            Some(s) => DbVal::Text(s),
            None => DbVal::Null,
        }
    }
}
impl From<Option<i64>> for DbVal {
    fn from(v: Option<i64>) -> Self {
        match v {
            Some(n) => DbVal::Int(n),
            None => DbVal::Null,
        }
    }
}

#[derive(Clone, Debug)]
pub struct DbRow {
    cols: Vec<DbVal>,
}

impl DbRow {
    pub fn i64(&self, idx: usize) -> Result<i64, AppError> {
        match self.cols.get(idx) {
            Some(DbVal::Int(v)) => Ok(*v),
            Some(DbVal::Float(v)) => Ok(*v as i64),
            other => Err(AppError::Internal(format!(
                "Columna {} no es entero: {:?}",
                idx, other
            ))),
        }
    }

    pub fn opt_i64(&self, idx: usize) -> Result<Option<i64>, AppError> {
        match self.cols.get(idx) {
            Some(DbVal::Null) | None => Ok(None),
            Some(DbVal::Int(v)) => Ok(Some(*v)),
            Some(DbVal::Float(v)) => Ok(Some(*v as i64)),
            other => Err(AppError::Internal(format!(
                "Columna {} no es entero opcional: {:?}",
                idx, other
            ))),
        }
    }

    pub fn f64(&self, idx: usize) -> Result<f64, AppError> {
        match self.cols.get(idx) {
            Some(DbVal::Float(v)) => Ok(*v),
            Some(DbVal::Int(v)) => Ok(*v as f64),
            other => Err(AppError::Internal(format!(
                "Columna {} no es decimal: {:?}",
                idx, other
            ))),
        }
    }

    pub fn string(&self, idx: usize) -> Result<String, AppError> {
        match self.cols.get(idx) {
            Some(DbVal::Text(s)) => Ok(s.clone()),
            Some(DbVal::Null) => Ok(String::new()),
            other => Err(AppError::Internal(format!(
                "Columna {} no es texto: {:?}",
                idx, other
            ))),
        }
    }

    pub fn opt_string(&self, idx: usize) -> Result<Option<String>, AppError> {
        match self.cols.get(idx) {
            Some(DbVal::Null) | None => Ok(None),
            Some(DbVal::Text(s)) => Ok(Some(s.clone())),
            other => Err(AppError::Internal(format!(
                "Columna {} no es texto opcional: {:?}",
                idx, other
            ))),
        }
    }
}

#[derive(Clone)]
pub enum DbBackend {
    Local(Arc<Mutex<rusqlite::Connection>>),
    Remote(Arc<libsql::Database>),
}

impl DbBackend {
    pub fn is_remote(&self) -> bool {
        matches!(self, DbBackend::Remote(_))
    }

    pub async fn execute(&self, sql: &str, params: Vec<DbVal>) -> Result<u64, AppError> {
        match self {
            DbBackend::Local(conn_arc) => {
                let conn = conn_arc
                    .lock()
                    .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;
                let rusq_vals: Vec<rusqlite::types::Value> = params
                    .into_iter()
                    .map(|v| match v {
                        DbVal::Null => rusqlite::types::Value::Null,
                        DbVal::Int(n) => rusqlite::types::Value::Integer(n),
                        DbVal::Float(f) => rusqlite::types::Value::Real(f),
                        DbVal::Text(s) => rusqlite::types::Value::Text(s),
                    })
                    .collect();
                let refs: Vec<&dyn rusqlite::ToSql> =
                    rusq_vals.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
                let affected = conn.execute(sql, refs.as_slice())?;
                Ok(affected as u64)
            }
            DbBackend::Remote(db) => {
                let conn = db.connect()?;
                let lib_vals: Vec<libsql::Value> = params
                    .into_iter()
                    .map(|v| match v {
                        DbVal::Null => libsql::Value::Null,
                        DbVal::Int(n) => libsql::Value::Integer(n),
                        DbVal::Float(f) => libsql::Value::Real(f),
                        DbVal::Text(s) => libsql::Value::Text(s),
                    })
                    .collect();
                let affected = conn.execute(sql, lib_vals).await?;
                Ok(affected)
            }
        }
    }

    pub async fn query_all(&self, sql: &str, params: Vec<DbVal>) -> Result<Vec<DbRow>, AppError> {
        match self {
            DbBackend::Local(conn_arc) => {
                let conn = conn_arc
                    .lock()
                    .map_err(|_| AppError::Internal("Error bloqueando conexión DB".to_string()))?;
                let rusq_vals: Vec<rusqlite::types::Value> = params
                    .into_iter()
                    .map(|v| match v {
                        DbVal::Null => rusqlite::types::Value::Null,
                        DbVal::Int(n) => rusqlite::types::Value::Integer(n),
                        DbVal::Float(f) => rusqlite::types::Value::Real(f),
                        DbVal::Text(s) => rusqlite::types::Value::Text(s),
                    })
                    .collect();
                let refs: Vec<&dyn rusqlite::ToSql> =
                    rusq_vals.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
                let mut stmt = conn.prepare(sql)?;
                let col_count = stmt.column_count();
                let mut rows_out = Vec::new();
                let mut rows = stmt.query(refs.as_slice())?;
                while let Some(r) = rows.next()? {
                    let mut cols = Vec::with_capacity(col_count);
                    for i in 0..col_count {
                        let val = match r.get_ref(i)? {
                            rusqlite::types::ValueRef::Null => DbVal::Null,
                            rusqlite::types::ValueRef::Integer(n) => DbVal::Int(n),
                            rusqlite::types::ValueRef::Real(f) => DbVal::Float(f),
                            rusqlite::types::ValueRef::Text(t) => {
                                DbVal::Text(String::from_utf8_lossy(t).to_string())
                            }
                            rusqlite::types::ValueRef::Blob(b) => {
                                DbVal::Text(String::from_utf8_lossy(b).to_string())
                            }
                        };
                        cols.push(val);
                    }
                    rows_out.push(DbRow { cols });
                }
                Ok(rows_out)
            }
            DbBackend::Remote(db) => {
                let conn = db.connect()?;
                let lib_vals: Vec<libsql::Value> = params
                    .into_iter()
                    .map(|v| match v {
                        DbVal::Null => libsql::Value::Null,
                        DbVal::Int(n) => libsql::Value::Integer(n),
                        DbVal::Float(f) => libsql::Value::Real(f),
                        DbVal::Text(s) => libsql::Value::Text(s),
                    })
                    .collect();
                let mut rows = conn.query(sql, lib_vals).await?;
                let col_count = rows.column_count() as usize;
                let mut rows_out = Vec::new();
                while let Some(r) = rows.next().await? {
                    let mut cols = Vec::with_capacity(col_count);
                    for i in 0..col_count {
                        let val = match r.get_value(i as i32)? {
                            libsql::Value::Null => DbVal::Null,
                            libsql::Value::Integer(n) => DbVal::Int(n),
                            libsql::Value::Real(f) => DbVal::Float(f),
                            libsql::Value::Text(s) => DbVal::Text(s),
                            libsql::Value::Blob(b) => {
                                DbVal::Text(String::from_utf8_lossy(&b).to_string())
                            }
                        };
                        cols.push(val);
                    }
                    rows_out.push(DbRow { cols });
                }
                Ok(rows_out)
            }
        }
    }

    pub async fn query_opt(&self, sql: &str, params: Vec<DbVal>) -> Result<Option<DbRow>, AppError> {
        let mut all = self.query_all(sql, params).await?;
        Ok(if all.is_empty() {
            None
        } else {
            Some(all.remove(0))
        })
    }
}

#[derive(Clone)]
pub struct AppState {
    pub db: DbBackend,
    pub is_remote: bool,
    pub db_path: PathBuf,
    pub uploads_dir: PathBuf,
    pub backups_dir: PathBuf,
    pub auth: AuthConfig,
    pub wompi_private_key: Option<String>,
    pub wompi_events_secret: Option<String>,
    pub alegra_email: Option<String>,
    pub alegra_token: Option<String>,
    pub alegra_base_url: Option<String>,
}

struct Migration {
    version: i64,
    name: &'static str,
    statements: &'static [&'static str],
}

/// Migraciones versionadas compatibles con SQLite local y Turso (LibSQL remoto).
const MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    name: "esquema_inicial_marisofi",
    statements: &[
        "CREATE TABLE IF NOT EXISTS configuracion (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            nombre_almacen TEXT NOT NULL DEFAULT 'Almacén Marisofi',
            nit TEXT NOT NULL DEFAULT '',
            telefono TEXT NOT NULL DEFAULT '',
            direccion TEXT NOT NULL DEFAULT '',
            moneda TEXT NOT NULL DEFAULT '$',
            prefijo_factura TEXT NOT NULL DEFAULT 'FAC',
            mensaje_pie TEXT NOT NULL DEFAULT 'Gracias por alquilar en Almacén Marisofi. Por favor devolver los vestuarios limpios y en buen estado en la fecha acordada.'
        )",
        "INSERT OR IGNORE INTO configuracion (id, nombre_almacen) VALUES (1, 'Almacén Marisofi')",
        "CREATE TABLE IF NOT EXISTS vestuarios (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            codigo TEXT NOT NULL UNIQUE,
            nombre TEXT NOT NULL,
            categoria TEXT NOT NULL DEFAULT 'General',
            talla TEXT NOT NULL DEFAULT 'Única',
            color TEXT NOT NULL DEFAULT '',
            precio_alquiler REAL NOT NULL DEFAULT 0.0,
            deposito REAL NOT NULL DEFAULT 0.0,
            stock_total INTEGER NOT NULL DEFAULT 0,
            stock_disponible INTEGER NOT NULL DEFAULT 0,
            descripcion TEXT NOT NULL DEFAULT '',
            imagen_url TEXT,
            creado_en TEXT NOT NULL,
            actualizado_en TEXT NOT NULL
        )",
        "CREATE INDEX IF NOT EXISTS idx_vestuarios_nombre ON vestuarios(nombre)",
        "CREATE INDEX IF NOT EXISTS idx_vestuarios_categoria ON vestuarios(categoria)",
        "CREATE TABLE IF NOT EXISTS facturas (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            numero_factura TEXT NOT NULL UNIQUE,
            codigo_verificacion TEXT NOT NULL,
            nombre_almacen TEXT NOT NULL DEFAULT 'Almacén Marisofi',
            nit_almacen TEXT NOT NULL DEFAULT '',
            telefono_almacen TEXT NOT NULL DEFAULT '',
            direccion_almacen TEXT NOT NULL DEFAULT '',
            cliente_nombre TEXT NOT NULL,
            cliente_telefono TEXT NOT NULL DEFAULT '',
            cliente_documento TEXT NOT NULL DEFAULT '',
            fecha_alquiler TEXT NOT NULL,
            fecha_devolucion TEXT NOT NULL,
            fecha_devuelto_real TEXT,
            estado TEXT NOT NULL DEFAULT 'ACTIVO',
            subtotal REAL NOT NULL DEFAULT 0.0,
            descuento REAL NOT NULL DEFAULT 0.0,
            deposito_total REAL NOT NULL DEFAULT 0.0,
            total REAL NOT NULL DEFAULT 0.0,
            notas TEXT NOT NULL DEFAULT '',
            creado_en TEXT NOT NULL
        )",
        "CREATE INDEX IF NOT EXISTS idx_facturas_estado ON facturas(estado)",
        "CREATE INDEX IF NOT EXISTS idx_facturas_fecha_devolucion ON facturas(fecha_devolucion)",
        "CREATE TABLE IF NOT EXISTS factura_items (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            factura_id INTEGER NOT NULL,
            vestuario_id INTEGER,
            codigo_vestuario TEXT NOT NULL,
            nombre_vestuario TEXT NOT NULL,
            talla TEXT NOT NULL DEFAULT '',
            categoria TEXT NOT NULL DEFAULT '',
            cantidad INTEGER NOT NULL,
            precio_unitario REAL NOT NULL,
            subtotal REAL NOT NULL,
            FOREIGN KEY (factura_id) REFERENCES facturas(id) ON DELETE CASCADE,
            FOREIGN KEY (vestuario_id) REFERENCES vestuarios(id) ON DELETE SET NULL
        )",
        "CREATE INDEX IF NOT EXISTS idx_factura_items_factura_id ON factura_items(factura_id)",
    ],
},
Migration {
    version: 2,
    name: "facturas_idempotencia_y_pago",
    statements: &[
        "ALTER TABLE facturas ADD COLUMN idempotency_key TEXT",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_facturas_idempotency ON facturas(idempotency_key)",
        "ALTER TABLE facturas ADD COLUMN link_pago TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE facturas ADD COLUMN pago_estado TEXT NOT NULL DEFAULT 'PENDIENTE'",
        "ALTER TABLE configuracion ADD COLUMN nequi_numero TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE configuracion ADD COLUMN link_pago_base TEXT NOT NULL DEFAULT ''",
    ],
},
Migration {
    version: 3,
    name: "facturas_wompi_webhook",
    statements: &[
        "ALTER TABLE facturas ADD COLUMN wompi_link_id TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE facturas ADD COLUMN pago_metodo TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE facturas ADD COLUMN pago_referencia TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE facturas ADD COLUMN pago_fecha TEXT",
        "CREATE INDEX IF NOT EXISTS idx_facturas_wompi_link_id ON facturas(wompi_link_id)",
    ],
},
Migration {
    version: 4,
    name: "solicitudes_clientes_y_alegra_dian",
    statements: &[
        // Tabla de solicitudes de alquiler realizadas por clientes en /catalogo
        "CREATE TABLE IF NOT EXISTS solicitudes (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            codigo_solicitud TEXT NOT NULL UNIQUE,
            cliente_nombre TEXT NOT NULL,
            cliente_telefono TEXT NOT NULL,
            cliente_documento TEXT NOT NULL DEFAULT '',
            cliente_email TEXT NOT NULL DEFAULT '',
            fecha_evento TEXT NOT NULL,
            fecha_devolucion TEXT NOT NULL,
            estado TEXT NOT NULL DEFAULT 'PENDIENTE',
            subtotal_estimado REAL NOT NULL DEFAULT 0.0,
            deposito_estimado REAL NOT NULL DEFAULT 0.0,
            notas TEXT NOT NULL DEFAULT '',
            factura_id INTEGER,
            creado_en TEXT NOT NULL,
            actualizado_en TEXT NOT NULL,
            FOREIGN KEY (factura_id) REFERENCES facturas(id) ON DELETE SET NULL
        )",
        "CREATE INDEX IF NOT EXISTS idx_solicitudes_estado ON solicitudes(estado)",
        "CREATE INDEX IF NOT EXISTS idx_solicitudes_fecha_evento ON solicitudes(fecha_evento)",
        "CREATE TABLE IF NOT EXISTS solicitud_items (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            solicitud_id INTEGER NOT NULL,
            vestuario_id INTEGER,
            codigo_vestuario TEXT NOT NULL,
            nombre_vestuario TEXT NOT NULL,
            talla TEXT NOT NULL DEFAULT '',
            categoria TEXT NOT NULL DEFAULT '',
            cantidad INTEGER NOT NULL,
            precio_unitario REAL NOT NULL,
            subtotal REAL NOT NULL,
            FOREIGN KEY (solicitud_id) REFERENCES solicitudes(id) ON DELETE CASCADE,
            FOREIGN KEY (vestuario_id) REFERENCES vestuarios(id) ON DELETE SET NULL
        )",
        "CREATE INDEX IF NOT EXISTS idx_solicitud_items_solicitud_id ON solicitud_items(solicitud_id)",
        // Campos fiscales y de integración Alegra DIAN en facturas
        "ALTER TABLE facturas ADD COLUMN cliente_tipo_doc TEXT NOT NULL DEFAULT 'CC'",
        "ALTER TABLE facturas ADD COLUMN cliente_email TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE facturas ADD COLUMN alegra_id TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE facturas ADD COLUMN alegra_numero TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE facturas ADD COLUMN alegra_cufe TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE facturas ADD COLUMN alegra_estado TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE facturas ADD COLUMN alegra_pdf_url TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE facturas ADD COLUMN alegra_xml_url TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE facturas ADD COLUMN alegra_error TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE facturas ADD COLUMN alegra_emitida_en TEXT",
        // Configuración de Alegra DIAN y Catálogo Público
        "ALTER TABLE configuracion ADD COLUMN alegra_email TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE configuracion ADD COLUMN alegra_token TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE configuracion ADD COLUMN alegra_plantilla_id TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE configuracion ADD COLUMN alegra_item_id TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE configuracion ADD COLUMN alegra_aplicar_iva INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE configuracion ADD COLUMN alegra_tax_id TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE configuracion ADD COLUMN alegra_timbrar_dian INTEGER NOT NULL DEFAULT 1",
        "ALTER TABLE configuracion ADD COLUMN catalogo_activo INTEGER NOT NULL DEFAULT 1",
        "ALTER TABLE configuracion ADD COLUMN catalogo_mensaje TEXT NOT NULL DEFAULT 'Explora nuestros vestuarios disponibles y agenda tu alquiler en minutos.'",
        "ALTER TABLE configuracion ADD COLUMN whatsapp_tienda TEXT NOT NULL DEFAULT ''",
    ],
}];

pub async fn init_db(
    db_path: &Path,
    turso_url: Option<String>,
    turso_token: Option<String>,
) -> Result<(DbBackend, bool), AppError> {
    let (backend, is_remote) = match (turso_url, turso_token) {
        (Some(url), Some(token)) if !url.trim().is_empty() && !token.trim().is_empty() => {
            tracing::info!("Conectando a base de datos remota Turso (LibSQL)...");
            let db = libsql::Builder::new_remote(url, token)
                .build()
                .await
                .map_err(|e| AppError::Internal(format!("Error conectando a Turso: {}", e)))?;
            (DbBackend::Remote(Arc::new(db)), true)
        }
        _ => {
            if let Some(parent) = db_path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    AppError::Internal(format!("No se pudo crear directorio de datos: {}", e))
                })?;
            }
            tracing::info!("Usando base de datos SQLite local: {}", db_path.display());
            let conn = rusqlite::Connection::open(db_path)?;
            conn.execute_batch(
                "PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL;",
            )?;
            (DbBackend::Local(Arc::new(Mutex::new(conn))), false)
        }
    };

    backend
        .execute(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                applied_at TEXT NOT NULL
            )",
            vec![],
        )
        .await?;

    run_migrations(&backend).await?;
    Ok((backend, is_remote))
}

async fn run_migrations(db: &DbBackend) -> Result<(), AppError> {
    for migration in MIGRATIONS {
        let applied = db
            .query_opt(
                "SELECT 1 FROM schema_migrations WHERE version = ?1",
                vec![DbVal::Int(migration.version)],
            )
            .await?
            .is_some();

        if !applied {
            tracing::info!(
                "Aplicando migración v{}: {}",
                migration.version,
                migration.name
            );
            for stmt in migration.statements {
                db.execute(stmt, vec![]).await?;
            }
            let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            db.execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                vec![
                    DbVal::Int(migration.version),
                    DbVal::Text(migration.name.to_string()),
                    DbVal::Text(now),
                ],
            )
            .await?;
        }
    }
    Ok(())
}

pub async fn get_alegra_credentials(state: &AppState) -> Result<Option<(String, String)>, AppError> {
    if let (Some(email), Some(token)) = (state.alegra_email.as_ref(), state.alegra_token.as_ref()) {
        if !email.trim().is_empty() && !token.trim().is_empty() {
            return Ok(Some((email.trim().to_string(), token.trim().to_string())));
        }
    }

    if let Some(row) = state
        .db
        .query_opt(
            "SELECT alegra_email, alegra_token FROM configuracion WHERE id = 1",
            vec![],
        )
        .await?
    {
        let email = row.string(0)?;
        let token = row.string(1)?;
        if !email.trim().is_empty() && !token.trim().is_empty() {
            return Ok(Some((email.trim().to_string(), token.trim().to_string())));
        }
    }

    Ok(None)
}

pub async fn get_configuracion_state(state: &AppState) -> Result<ConfiguracionAlmacen, AppError> {
    let alegra_env = state.alegra_email.is_some() && state.alegra_token.is_some();
    get_configuracion(
        &state.db,
        state.wompi_private_key.is_some(),
        state.wompi_events_secret.is_some(),
        state.alegra_email.as_deref(),
        alegra_env,
    )
    .await
}

pub async fn get_configuracion(
    db: &DbBackend,
    wompi_activo: bool,
    wompi_webhook_activo: bool,
    env_alegra_email: Option<&str>,
    alegra_desde_env: bool,
) -> Result<ConfiguracionAlmacen, AppError> {
    let row = db
        .query_opt(
            "SELECT nombre_almacen, nit, telefono, direccion, moneda, prefijo_factura, mensaje_pie,
                    nequi_numero, link_pago_base,
                    alegra_email, alegra_token, alegra_plantilla_id, alegra_item_id,
                    alegra_aplicar_iva, alegra_tax_id, alegra_timbrar_dian,
                    catalogo_activo, catalogo_mensaje, whatsapp_tienda
             FROM configuracion WHERE id = 1",
            vec![],
        )
        .await?
        .ok_or_else(|| AppError::NotFound("Configuración no encontrada".to_string()))?;

    let db_alegra_email = row.string(9)?;
    let db_alegra_token = row.string(10)?;
    let alegra_activo =
        alegra_desde_env || (!db_alegra_email.trim().is_empty() && !db_alegra_token.trim().is_empty());
    let effective_email = if alegra_desde_env {
        env_alegra_email.unwrap_or("").to_string()
    } else {
        db_alegra_email
    };

    Ok(ConfiguracionAlmacen {
        nombre_almacen: row.string(0)?,
        nit: row.string(1)?,
        telefono: row.string(2)?,
        direccion: row.string(3)?,
        moneda: row.string(4)?,
        prefijo_factura: row.string(5)?,
        mensaje_pie: row.string(6)?,
        nequi_numero: row.string(7)?,
        link_pago_base: row.string(8)?,
        wompi_activo,
        wompi_webhook_activo,
        alegra_email: effective_email,
        alegra_token: None,
        alegra_activo,
        alegra_desde_env,
        alegra_plantilla_id: row.string(11)?,
        alegra_item_id: row.string(12)?,
        alegra_aplicar_iva: row.i64(13)? != 0,
        alegra_tax_id: row.string(14)?,
        alegra_timbrar_dian: row.i64(15)? != 0,
        catalogo_activo: row.i64(16)? != 0,
        catalogo_mensaje: row.string(17)?,
        whatsapp_tienda: row.string(18)?,
    })
}

pub async fn create_backup(state: &AppState) -> Result<PathBuf, AppError> {
    if state.is_remote {
        return Err(AppError::BadRequest(
            "En modo nube (Turso) los respaldos son automáticos en Turso. También puedes exportar CSV de inventario y facturas.".to_string(),
        ));
    }

    std::fs::create_dir_all(&state.backups_dir)
        .map_err(|e| AppError::Internal(format!("No se pudo crear directorio backups: {}", e)))?;

    let timestamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let backup_path = state
        .backups_dir
        .join(format!("marisofi_backup_{}.db", timestamp));

    let escaped = backup_path.to_string_lossy().replace('\'', "''");
    state
        .db
        .execute(&format!("VACUUM INTO '{}'", escaped), vec![])
        .await?;

    Ok(backup_path)
}
