# Almacén Marisofi — Sistema de Gestión de Inventarios y Facturación Electrónica

Sistema de gestión de inventarios para vestuarios de baile desarrollado en **Rust** (Axum + SQLite embebido) con interfaz móvil instalable (**PWA**) optimizada para velocidad, confiabilidad y fácil mantenimiento a lo largo del tiempo.

## Funcionalidades Principales

1. **Gestión completa de Vestuarios**:
   - Ingresar nuevos vestuarios (nombre, código automático o manual, categoría de baile, talla, color, precio de alquiler, depósito sugerido, stock y foto desde la cámara del celular).
   - Consultar, buscar y filtrar por categoría o disponibilidad.
   - Modificar datos completos o realizar **ajuste rápido de precio y stock** con un toque.
   - Eliminar vestuarios (protegido contra borrado si tienen alquileres activos; conserva siempre el historial de facturas anteriores).
2. **Portal Público para Clientes (`/catalogo`) y Solicitudes**:
   - Catálogo público en vivo (sin contraseña para el cliente) conectado al inventario real: búsqueda, filtros por categoría, talla y disponibilidad.
   - Los clientes pueden seleccionar varios vestuarios, elegir fechas y enviar una **solicitud de alquiler** con código de seguimiento (`SOL-AAAA-XXXX`) y confirmación opcional por WhatsApp.
   - Las solicitudes llegan a la pestaña **Solicitudes** del panel administrativo sin descontar stock hasta que el almacén las **apruebe y convierta en alquiler/factura en 1 clic**.
3. **Facturación Electrónica DIAN con Alegra + Pagos Wompi**:
   - Encabezado con el nombre del almacén (**Almacén Marisofi**, configurable desde Ajustes), fecha de alquiler y **fecha para devolver**.
   - Integración directa con la API de **Alegra Colombia** para emitir y timbrar **Facturas Electrónicas validadas por la DIAN** (creación automática de contactos DIAN, soporte de IVA configurable, obtención de número DIAN, **CUFE**, enlace **PDF** y **XML** oficial).
   - Generación de links de pago **Wompi** (Nequi / PSE / Tarjetas) con webhook SHA-256 automático.
   - Descuento automático del stock disponible al emitir la factura y **reposición automática** al marcarla como devuelta o anularla.
   - Vista imprimible / **Guardar como PDF** y botón **Compartir / WhatsApp**.
4. **Panel Inteligente y Mantenimiento**:
   - Alertas automáticas de **solicitudes pendientes**, **alquileres vencidos**, devoluciones para hoy y **vestuarios con stock bajo**.
   - Exportación en un clic a **CSV** (Excel) de inventario y facturas (incluyendo número DIAN y CUFE).
   - Respaldo automático y manual de la base de datos SQLite / nube Turso.

## Cómo Iniciar el Sistema

Abre PowerShell en esta carpeta y ejecuta:

```powershell
.\iniciar.ps1
```

El servidor mostrará dos enlaces:
- **En este equipo**: `http://localhost:8080`
- **En tu celular (mismo Wi-Fi)**: `http://<IP-LOCAL>:8080`

> Para instalarlo como app en tu celular: ábrelo en Chrome (Android) o Safari (iPhone) y selecciona **"Agregar a pantalla de inicio"**.

> Si tu celular no puede conectarse por Wi-Fi, asegúrate de permitir el puerto `8080` en el Firewall de Windows (perfil Privado).

## Cómo Actualizar el Sistema con el Tiempo

El sistema está diseñado para evolucionar sin perder datos:
- **Base de datos con migraciones versionadas** (`src/db.rs`): cada nueva tabla o columna que se agregue en futuras versiones se registra en `MIGRATIONS` y se aplica automáticamente al iniciar, conservando todos tus vestuarios y facturas.
- **Control de versiones Git** ya inicializado en el proyecto.
- **Actualización en un comando**:

```powershell
.\actualizar.ps1
```

Este script respalda automáticamente tu base de datos en `backups/`, ejecuta las pruebas automatizadas (`cargo test`) y compila la nueva versión optimizada en Rust.

## Estructura del Proyecto

```text
├── Cargo.toml               # Dependencias y perfil optimizado de Rust
├── src/
│   ├── main.rs              # Arranque del servidor y detección de IP móvil
│   ├── app.rs               # Rutas API y servidor de interfaz móvil
│   ├── db.rs                # SQLite + motor de migraciones versionadas + respaldos
│   ├── models.rs            # Estructuras de datos (Vestuario, Factura, Dashboard)
│   ├── error.rs             # Manejo uniforme de errores HTTP
│   └── handlers/
│       ├── vestuarios.rs    # CRUD, ajustes rápidos y subida de fotos
│       ├── facturas.rs      # Facturación electrónica, devoluciones, HTML PDF y CSV
│       └── sistema.rs       # Dashboard, configuración, respaldos y CSV inventario
├── static/                  # Interfaz móvil PWA (HTML, CSS, JS, manifest, SW)
├── tests/api_tests.rs       # Pruebas automatizadas de extremo a extremo
├── iniciar.ps1              # Iniciar servidor
├── actualizar.ps1           # Respaldar, probar y actualizar
└── respaldar.ps1            # Respaldo manual de base de datos
```
