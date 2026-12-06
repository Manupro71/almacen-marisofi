use crate::auth;
use crate::db::AppState;
use crate::handlers::{facturas, sistema, solicitudes, vestuarios};
use axum::{
    middleware,
    routing::{get, patch, post},
    Router,
};
use std::path::PathBuf;
use tower_http::compression::CompressionLayer;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

pub fn build_router(state: AppState, static_dir: PathBuf) -> Router {
    let uploads_dir = state.uploads_dir.clone();
    let index_file = static_dir.join("index.html");
    let catalogo_file = static_dir.join("catalogo.html");

    let api_routes = Router::new()
        // Autenticación
        .route("/auth/status", get(auth::auth_status))
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        // Portal Público de Clientes (sin login)
        .route("/public/catalogo", get(solicitudes::catalogo_publico))
        .route("/public/solicitudes", post(solicitudes::crear_solicitud_publica))
        .route(
            "/public/solicitudes/{codigo}",
            get(solicitudes::consultar_solicitud_publica),
        )
        // Sistema y Dashboard
        .route("/health", get(sistema::health))
        .route("/dashboard", get(sistema::dashboard))
        .route(
            "/configuracion",
            get(sistema::obtener_configuracion).put(sistema::actualizar_configuracion),
        )
        .route("/alegra/probar", post(sistema::probar_alegra))
        .route("/respaldo", post(sistema::generar_respaldo))
        .route("/exportar/inventario.csv", get(sistema::exportar_inventario_csv))
        .route("/exportar/facturas.csv", get(facturas::exportar_facturas_csv))
        // Vestuarios
        .route(
            "/vestuarios",
            get(vestuarios::listar_vestuarios).post(vestuarios::crear_vestuario),
        )
        .route(
            "/vestuarios/{id}",
            get(vestuarios::obtener_vestuario)
                .put(vestuarios::actualizar_vestuario)
                .delete(vestuarios::eliminar_vestuario),
        )
        .route("/vestuarios/{id}/ajuste", patch(vestuarios::ajuste_rapido))
        .route("/uploads", post(vestuarios::subir_imagen))
        // Solicitudes de Clientes (Admin)
        .route("/solicitudes", get(solicitudes::listar_solicitudes))
        .route(
            "/solicitudes/{id}",
            get(solicitudes::obtener_solicitud).delete(solicitudes::eliminar_solicitud),
        )
        .route(
            "/solicitudes/{id}/aprobar",
            post(solicitudes::aprobar_solicitud),
        )
        .route(
            "/solicitudes/{id}/rechazar",
            post(solicitudes::rechazar_solicitud),
        )
        // Facturas Electrónicas + Alegra DIAN
        .route(
            "/facturas",
            get(facturas::listar_facturas).post(facturas::crear_factura),
        )
        .route("/facturas/{id}", get(facturas::obtener_factura))
        .route("/facturas/{id}/html", get(facturas::factura_html))
        .route("/facturas/{id}/devolver", post(facturas::devolver_factura))
        .route("/facturas/{id}/anular", post(facturas::anular_factura))
        .route("/facturas/{id}/pago", post(facturas::actualizar_pago))
        .route("/facturas/{id}/link-pago", post(facturas::regenerar_link_pago))
        .route("/facturas/{id}/alegra", post(facturas::emitir_alegra))
        .route(
            "/facturas/{id}/alegra/sincronizar",
            post(facturas::sincronizar_alegra),
        )
        .route("/webhooks/wompi", post(facturas::webhook_wompi))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_auth,
        ));

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        .nest("/api", api_routes)
        .nest_service("/uploads", ServeDir::new(uploads_dir))
        .route_service("/catalogo", ServeFile::new(catalogo_file.clone()))
        .route_service("/catalogo/", ServeFile::new(catalogo_file.clone()))
        .route_service("/tienda", ServeFile::new(catalogo_file))
        .fallback_service(ServeDir::new(static_dir).not_found_service(ServeFile::new(index_file)))
        .layer(CompressionLayer::new())
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
