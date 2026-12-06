# Guía Rápida de Capacitación — Almacén Marisofi
**Sistema de Inventario y Facturación Electrónica de Vestuarios de Baile**

---

## 1. Cómo entrar e instalar en el celular
1. Abre el enlace del sistema en el navegador de tu celular (**Chrome** en Android o **Safari** en iPhone).
2. Inicia sesión con el **usuario** y **contraseña** entregados por administración *(la sesión queda guardada por 30 días)*.
3. **Instalar como app:**
   - **Android (Chrome):** toca `⋮` (arriba a la derecha) → **Agregar a pantalla de inicio / Instalar**.
   - **iPhone (Safari):** toca **Compartir** (abajo al centro) → **Agregar a inicio**.

---

## 2. Conoce las 5 pestañas inferiores
- **Inicio:** resumen de ingresos del mes y del día, enlace para compartir el **Catálogo Público (`/catalogo`)**, alertas de **solicitudes pendientes**, **devoluciones vencidas** y **vestuarios con stock bajo**.
- **Vestuarios:** catálogo completo para buscar, agregar, editar precios/stock o eliminar prendas.
- **Solicitudes:** reservas y agendamientos enviados por los clientes desde el catálogo público para aprobar en 1 clic.
- **Alquilar:** carrito para armar un alquiler y emitir la factura.
- **Facturas:** historial de todas las facturas activas, vencidas, devueltas y su estado ante la **DIAN (Alegra)**.

---

## 3. Cómo ingresar un vestuario nuevo
1. Ve a **Vestuarios** y toca **+ Nuevo** *(o el botón `+` arriba a la derecha)*.
2. Completa los datos: **Nombre**, **Categoría de baile**, **Talla**, **Color**, **Precio de alquiler**, **Depósito sugerido** y **Stock total**. *(El código se genera solo si lo dejas vacío).*
3. Opcional: toca **Foto del vestuario** para tomar una foto directa con la cámara del celular.
4. Toca **Guardar Vestuario**.

---

## 4. Cómo cambiar precios, stock o eliminar un vestuario
- **Cambio rápido de precio o stock:** en la tarjeta del vestuario toca **Precio / Stock**, ajusta con `-` / `+` o escribe el nuevo precio y toca **Aplicar Cambios**.
- **Editar datos completos o eliminar:** toca **Editar** en el vestuario. Al final del formulario encontrarás el botón rojo **Eliminar Vestuario**.
  > *Nota:* El sistema no permite eliminar un vestuario si actualmente tiene un alquiler activo pendiente de devolución.

---

## 5. Cómo alquilar y generar la Factura Electrónica
1. Desde **Vestuarios**, toca **Alquilar** en cada prenda que el cliente se va a llevar *(o entra directo a **Alquilar → + Elegir del catálogo**)*.
2. Ve a la pestaña **Alquilar** y ajusta las cantidades con `-` y `+`.
3. Llena los datos del cliente (**Nombre**, teléfono/WhatsApp y documento opcional).
4. Verifica la **Fecha de alquiler** (sale hoy por defecto) y elige la **Fecha para devolver** *(puedes usar los botones rápidos `+1`, `+2`, `+3` o `+7 días`)*.
5. Toca **Generar Factura Electrónica**.
   - El stock disponible se **descuenta automáticamente**.
   - Se abrirá la factura electrónica de **Almacén Marisofi** lista para:
     - **Imprimir / PDF:** guardar o imprimir el comprobante formal.
     - **Compartir / WhatsApp:** enviar el resumen directamente al cliente.

---

## 6. Cómo registrar una devolución (¡Muy importante!)
Cuando el cliente devuelva los vestuarios:
1. Ve a **Facturas** (o tócala desde las alertas en **Inicio**).
2. Abre la factura del cliente.
3. Revisa que todas las prendas estén completas y toca el botón verde **Marcar como Devuelto (Reponer Stock)**.
4. **¡Listo!** Las prendas vuelven automáticamente a estar disponibles en el inventario.

> *Si una factura se creó por error:* ábrela y toca **Anular Factura** (también devuelve el stock automáticamente).

---

## 7. Cómo atender Solicitudes de Clientes (`/catalogo`)
1. Comparte el enlace de tu catálogo público (`tu-sitio.com/catalogo`) en WhatsApp o Instagram usando el botón **Copiar link** en **Inicio**.
2. Cuando un cliente agenda un vestuario, aparece un aviso amarillo en **Inicio** y un contador en la pestaña **Solicitudes** *(el stock aún no se descuenta)*.
3. Abre la solicitud, revisa las prendas y fechas y toca **✓ Aprobar y Convertir en Alquiler / Factura**: el sistema descuenta el stock y crea la factura lista para enviar por WhatsApp.

---

## 8. Cómo emitir Factura Electrónica DIAN con Alegra
1. *(Solo la primera vez)* Ve a **Ajustes** → sección **Facturación Electrónica DIAN (Alegra)**, ingresa tu correo y Token API de Alegra, toca **Probar Conexión y Cargar Catálogos**, elige tu resolución DIAN (y si manejan IVA o no) y guarda.
2. En cualquier factura de **Facturas**, abre el detalle y toca **Emitir Factura DIAN (Alegra)**.
3. Verifica la cédula/NIT, correo del cliente, forma y método de pago, y confirma. El sistema emitirá la factura en Alegra, guardará el **número DIAN**, **CUFE**, y enlaces directos al **PDF** y **XML**.

---

## 9. Consejos diarios para el equipo
- Revisa **Inicio** cada mañana para ver qué clientes tienen **devolución para hoy o vencida** y escribirles por WhatsApp.
- Si ves vestuarios en **Alertas de Stock Bajo**, revisa si hace falta marcar devoluciones pendientes o reponer inventario.
- En **Ajustes** (ícono de engranaje arriba a la derecha) puedes descargar el inventario o las facturas en **Excel (CSV)** cuando administración lo solicite.
