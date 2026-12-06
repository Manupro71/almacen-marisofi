# Cómo subir Almacén Marisofi gratis 24/7 (Render + Turso)

Esta guía te permite tener **Almacén Marisofi** funcionando desde tu celular **incluso cuando tu PC esté apagada**, con costo **\$0/mes**, HTTPS automático (candado verde), inicio de sesión con contraseña y base de datos persistente en la nube.

---

## Paso 1: Crear tu base de datos gratis en Turso (2 minutos)
1. Entra a https://turso.tech y crea una cuenta gratis (puedes iniciar sesión con GitHub; **no pide tarjeta**).
2. Haz clic en **Create Database**:
   - **Name:** `almacen-marisofi`
   - **Location:** elige la región más cercana (ej. `gru` São Paulo o `iad` Virginia).
3. Dentro de tu base de datos recién creada:
   - Copia la **Database URL** (empieza por `libsql://almacen-marisofi-...turso.io`).
   - Haz clic en **Create Token** (permisos *Read & Write*, sin expiración) y copia el **Auth Token**.

---

## Paso 2: Subir el proyecto a GitHub (privado)
1. Crea un repositorio **privado** en https://github.com/new llamado `almacen-marisofi`.
2. Abre PowerShell en la carpeta del proyecto (`c:\Users\Manuel\Desktop\Software 1`) y ejecuta:
   ```powershell
   git remote add origin https://github.com/TU-USUARIO/almacen-marisofi.git
   git push -u origin master
   ```

---

## Paso 3: Desplegar gratis en Render (3 minutos)
1. Entra a https://render.com e inicia sesión con GitHub (**no pide tarjeta**).
2. Haz clic en **New + → Web Service** y selecciona tu repositorio `almacen-marisofi`.
3. Render detectará automáticamente el `Dockerfile` (si pregunta *Language/Runtime*, elige **Docker** y plan **Free**).
4. En **Environment Variables**, agrega estas variables:
   - `ADMIN_USER` = `marisofi` *(o el usuario que prefieras)*
   - `ADMIN_PASSWORD` = *(tu contraseña secreta para entrar desde el celular)*
   - `TURSO_DATABASE_URL` = *(la URL `libsql://...` que copiaste de Turso)*
   - `TURSO_AUTH_TOKEN` = *(el token que copiaste de Turso)*
   - **Opcionales (Alegra DIAN):** `ALEGRA_EMAIL` y `ALEGRA_TOKEN` *(también puedes guardarlas directamente desde Ajustes dentro de la app)*
   - **Opcionales (Wompi):** `WOMPI_PRIVATE_KEY` y `WOMPI_EVENTS_SECRET`
5. Haz clic en **Deploy Web Service**.

En unos minutos Render te dará tu enlace permanente con HTTPS:
- **Panel administrativo (con contraseña):** `https://almacen-marisofi.onrender.com`
- **Catálogo público para clientes (sin contraseña):** `https://almacen-marisofi.onrender.com/catalogo`

---

## Paso 4: Instalar como App en tu celular
1. Abre tu enlace `https://almacen-marisofi.onrender.com` en Chrome (Android) o Safari (iPhone).
2. Inicia sesión con tu usuario y contraseña (la sesión dura 30 días).
3. Toca **Agregar a pantalla de inicio** → tendrás el ícono de **Almacén Marisofi** como una app nativa.

---

## Cómo actualizar el sistema en el futuro
Cada vez que agreguemos una función nueva aquí en tu PC:
```powershell
git add .
git commit -m "Nueva mejora"
git push
```
Render detectará el cambio y actualizará el servidor automáticamente **sin perder ningún vestuario, foto ni factura**.
