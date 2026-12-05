use crate::error::AppError;
use crate::models::ConfiguracionAlmacen;
use chrono::Local;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Mutex<Connection>>,
    pub db_path: PathBuf,
    pub uploads_dir: PathBuf,
    pub backups_dir: PathBuf,
}

struct Migration {
    version: i64,
    name: &'static str,
    sql: &'static str,
}

/// Migraciones versionadas: permite actualizar el sistema en el futuro
/// sin perder datos existentes de vestuarios ni facturas.
const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "esquema_inicial_marisofi",
        sql: "
        CREATE TABLE IF NOT EXISTS configuracion (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            nombre_almacen TEXT NOT NULL DEFAULT 'Almacén Marisofi',
            nit TEXT NOT NULL DEFAULT '',
            telefono TEXT NOT NULL DEFAULT '',
            direccion TEXT NOT NULL DEFAULT '',
            moneda TEXT NOT NULL DEFAULT '$',
            prefijo_factura TEXT NOT NULL DEFAULT 'FAC',
            mensaje_pie TEXT NOT NULL DEFAULT 'Gracias por alquilar en Almacén Marisofi. Por favor devolver los vestuarios limpios y en buen estado en la fecha acordada.'
        );

        INSERT OR IGNORE INTO configuracion (id, nombre_almacen) VALUES (1, 'Almacén Marisofi');

        CREATE TABLE IF NOT EXISTS vestuarios (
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
        );

        CREATE INDEX IF NOT EXISTS idx_vestuarios_nombre ON vestuarios(nombre);
        CREATE INDEX IF NOT EXISTS idx_vestuarios_categoria ON vestuarios(categoria);

        CREATE TABLE IF NOT EXISTS facturas (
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
        );

        CREATE INDEX IF NOT EXISTS idx_facturas_estado ON facturas(estado);
        CREATE INDEX IF NOT EXISTS idx_facturas_fecha_devolucion ON facturas(fecha_devolucion);

        CREATE TABLE IF NOT EXISTS factura_items (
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
        );

        CREATE INDEX IF NOT EXISTS idx_factura_items_factura_id ON factura_items(factura_id);
        ",
    },
];

pub fn init_db(db_path: &Path) -> Result<Connection, AppError> {
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| AppError::Internal(format!("No se pudo crear directorio de datos: {}", e)))?;
    }

    let conn = Connection::open(db_path)?;
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA foreign_keys = ON;
        PRAGMA synchronous = NORMAL;
        CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            applied_at TEXT NOT NULL
        );
        ",
    )?;

    run_migrations(&conn)?;
    Ok(conn)
}

fn run_migrations(conn: &Connection) -> Result<(), AppError> {
    for migration in MIGRATIONS {
        let already_applied: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = ?1)",
                params![migration.version],
                |row| row.get(0),
            )
            .unwrap_or(false);

        if !already_applied {
            tracing::info!(
                "Aplicando migración v{}: {}",
                migration.version,
                migration.name
            );
            conn.execute_batch(migration.sql)?;
            let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            conn.execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                params![migration.version, migration.name, now],
            )?;
        }
    }
    Ok(())
}

pub fn get_configuracion(conn: &Connection) -> Result<ConfiguracionAlmacen, AppError> {
    let config = conn.query_row(
        "SELECT nombre_almacen, nit, telefono, direccion, moneda, prefijo_factura, mensaje_pie
         FROM configuracion WHERE id = 1",
        [],
        |row| {
            Ok(ConfiguracionAlmacen {
                nombre_almacen: row.get(0)?,
                nit: row.get(1)?,
                telefono: row.get(2)?,
                direccion: row.get(3)?,
                moneda: row.get(4)?,
                prefijo_factura: row.get(5)?,
                mensaje_pie: row.get(6)?,
            })
        },
    )?;
    Ok(config)
}

pub fn create_backup(conn: &Connection, backups_dir: &Path) -> Result<PathBuf, AppError> {
    std::fs::create_dir_all(backups_dir)
        .map_err(|e| AppError::Internal(format!("No se pudo crear directorio backups: {}", e)))?;

    let timestamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let backup_path = backups_dir.join(format!("marisofi_backup_{}.db", timestamp));

    let escaped = backup_path
        .to_string_lossy()
        .replace('\'', "''");
    conn.execute(&format!("VACUUM INTO '{}'", escaped), [])?;

    Ok(backup_path)
}
