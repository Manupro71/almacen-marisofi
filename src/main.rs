use marisofi_inventario::app::build_router;
use marisofi_inventario::auth::build_auth_config;
use marisofi_inventario::db::{init_db, AppState};
use std::net::SocketAddr;
use std::path::PathBuf;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "marisofi_inventario=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8080);

    let data_dir = PathBuf::from(std::env::var("DATA_DIR").unwrap_or_else(|_| "data".to_string()));
    let db_path = data_dir.join("marisofi.db");
    let uploads_dir = data_dir.join("uploads");
    let backups_dir = PathBuf::from(
        std::env::var("BACKUPS_DIR").unwrap_or_else(|_| "backups".to_string()),
    );
    let static_dir = PathBuf::from(
        std::env::var("STATIC_DIR").unwrap_or_else(|_| "static".to_string()),
    );

    let turso_url = std::env::var("TURSO_DATABASE_URL").ok();
    let turso_token = std::env::var("TURSO_AUTH_TOKEN").ok();
    let wompi_private_key = std::env::var("WOMPI_PRIVATE_KEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let wompi_events_secret = std::env::var("WOMPI_EVENTS_SECRET")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let alegra_email = std::env::var("ALEGRA_EMAIL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let alegra_token = std::env::var("ALEGRA_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let alegra_base_url = std::env::var("ALEGRA_BASE_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let admin_user = std::env::var("ADMIN_USER").unwrap_or_else(|_| "marisofi".to_string());
    let admin_password = std::env::var("ADMIN_PASSWORD").ok();
    let auth = build_auth_config(admin_user, admin_password);

    let _ = std::fs::create_dir_all(&uploads_dir);
    let _ = std::fs::create_dir_all(&backups_dir);

    let (db, is_remote) = init_db(&db_path, turso_url, turso_token)
        .await
        .expect("Error inicializando la base de datos");

    let state = AppState {
        db,
        is_remote,
        db_path,
        uploads_dir,
        backups_dir,
        auth: auth.clone(),
        wompi_private_key: wompi_private_key.clone(),
        wompi_events_secret: wompi_events_secret.clone(),
        alegra_email: alegra_email.clone(),
        alegra_token: alegra_token.clone(),
        alegra_base_url,
    };

    let router = build_router(state, static_dir);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));

    println!("============================================================");
    println!(
        "  ALMACÉN MARISOFI — Sistema de Inventarios (Rust v{})",
        env!("CARGO_PKG_VERSION")
    );
    println!("============================================================");
    println!("  En este equipo : http://localhost:{}", port);
    println!("  Catálogo clientes: http://localhost:{}/catalogo", port);
    if let Ok(ip) = local_ip_address::local_ip() {
        println!("  En tu celular  : http://{}:{}  (mismo Wi-Fi)", ip, port);
        println!("  Catálogo móvil : http://{}:{}/catalogo", ip, port);
    }
    println!(
        "  Base de datos  : {}",
        if is_remote {
            "Turso (LibSQL Nube)"
        } else {
            "SQLite local (data/marisofi.db)"
        }
    );
    println!(
        "  Autenticación  : {}",
        if auth.enabled {
            "Activada (usuario/contraseña)"
        } else {
            "Desactivada (modo local)"
        }
    );
    println!(
        "  Pagos Wompi    : {}",
        if wompi_private_key.is_some() {
            "Activo (links Nequi / PSE automáticos)"
        } else {
            "Manual (Nequi / link configurado en Ajustes)"
        }
    );
    println!(
        "  Webhook Wompi  : {}",
        if wompi_events_secret.is_some() {
            "Activo (actualización automática de pagos)"
        } else {
            "Pendiente (configura WOMPI_EVENTS_SECRET)"
        }
    );
    println!(
        "  Alegra (DIAN)  : {}",
        if alegra_email.is_some() && alegra_token.is_some() {
            "Activo vía variables de entorno"
        } else {
            "Configurable desde Ajustes (o ALEGRA_EMAIL / ALEGRA_TOKEN)"
        }
    );
    println!("============================================================");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("No se pudo abrir el puerto especificado");
    axum::serve(listener, router)
        .await
        .expect("Error ejecutando el servidor web");
}
