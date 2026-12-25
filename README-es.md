<div align="center">

# ⚡ ntsx

**Corre cualquier script de Node/TS con dependencias efímeras — sin `npm install`, sin contaminar tu proyecto.**

```bash
ntsx run --with chalk -e "import c from 'chalk'; console.log(c.green('hola mundo'))"
```

**Siembra, corre, restaura. Tu `node_modules` queda tal cual.**
*Estilo `uv --with` para Node.js.*

> 🌐 [English](/README.md)

---

<p>
  <b>npm run</b> ·
  <b>tsx</b> ·
  <b>npx</b> ·
  <b>uv --with</b> ·
  <b>Node ≥ 26</b>
</p>

</div>

---

## ¿Qué es esto?

`ntsx` ejecuta un script (`.js`, `.ts`, `.tsx`, o código inline con `-e`) y le da **dependencias
efímeras**: las instala sobre la marcha en un caché aislado `~/.cache/ntsx`, las enlaza con un
`node_modules` temporal, y **restaura tu `node_modules` real al terminar**.

Un snippet, un scraper, una API de prueba, un QR en el terminal... **sin tocar el `package.json`**
de tu proyecto. Como `uv --with`, pero para Node.

```bash
# script con deps que NO tienes instaladas
ntsx run --with axios --with jsdom examples/scrape.ts

# código inline, sin crear ni un archivo
ntsx run --with qrcode -e "import QR from 'qrcode'; QR.toString('https://npmjs.com/package/@kreisler/ntsx', {type:'terminal', small:true}).then(console.log)"

# con versiones
ntsx run --with chalk@^4 script.js arg1

# fijando versión de Node
ntsx run --node 26.15.0 script.ts

# generar lockfile
ntsx lock script.ts

# ejecutar tool efímera
ntsx tool prettier --write script.ts

# pasando argumentos al script
ntsx run --with axios diario.ts --fecha hoy
```

## ¿Por qué ntsx y no <del>npx/tsx/npm</del>?

| Lo que quieres hacer | npx | tsx | ntsx |
|---|---|---|---|
| Correr TS sin instalar nada | ❌ no transpila | ✅ | ✅ |
| Usar una dep que no tienes instalada | ⚠️ `npx -p chalk` (feo) | ❌ hay que `npm i` | ✅ `--with chalk` |
| Repetibles, con versiones | ⚠️ | ❌ | ✅ `--with @scope/pkg@^2` |
| Sin tocar tu `package.json` | ✅ | ❌ | ✅ |
| Sin romper tu `node_modules` | ❌ suele ensuciar | ⚠️ | ✅ (se restaura) |
| Caché reutilizable entre corridas | ⚠️ | ❌ | ✅ `~/.cache/ntsx` |

**Orden de los flags**: lo de **antes** del script es del runner, lo de **después** es del script
(igual que tsx):

```bash
ntsx run --tsx-args "--tsconfig=tsconfig.custom.json" src/main.ts --verbose
#                       ↑ flags del runner                    ↑ flags del script
```

**Args del eval con `-e`**: el código inline sigue la convención clásica de `node -e` / `tsx -e` —
los argumentos del script van **después** de un separador `--` (si no, flags como `-h` o `--name=x`
los captura el propio CLI o node):

```bash
ntsx run --with argv2object -e "import a from 'argv2object'; console.log(a())" -- -h --name=Kreisler --is-admin
#                                                                          ↑ args del script
```

## Ejemplos reales

```bash
# 🕷️ Scraper con axios + jsdom
ntsx run --with axios --with jsdom examples/scrape.ts https://example.com
# title:  Example Domain
# h1:     Example Domain
# links:  1

# 📟 QR escaneable directo en tu terminal
ntsx run --with qrcode examples/qr.ts "https://npmjs.com/package/@kreisler/ntsx"

# 🚀 API con Express
ntsx run --with express examples/express-api.ts

# ⚡️ API con Hono (+ servidor nativo de node)
ntsx run --with @hono/node-server --with hono examples/hono-api.ts

# 🛠️ Stacks complejos (Express + Axios + CORS + Multer + Zod)
ntsx run --with express --with axios --with cors --with multer --with zod examples/21-express-stack.ts

# 🔐 Autenticación JWT con Hono + JOSE
ntsx run --with hono --with @hono/node-server --with jose examples/22-hono-jwt.ts

# 🔑 Generador TOTP + Código QR (Axios + OTPAuth + QRCode)
ntsx run --with axios --with otpauth --with qrcode examples/23-otpauth-qr.ts

# 🎯 Argumentos pasados al script
ntsx run --with argv2object examples/24-argv.ts --name=Kreisler archivo.txt --debug

# 🎯 Eval inline + args del script (usar -- como separador)
ntsx run --with argv2object -e "import a from 'argv2object'; console.log(a(true))" -- -h --help --name=Kreisler --is-admin
```

### Servidores de verdad: `ntsx` + pm2

`ntsx` se reenvía a un `spawn` asíncrono y **restaura el `node_modules` incluso si lo matan** con
`SIGINT`/`SIGTERM` (Ctrl+C o `pm2 stop`). Así un server aguanta las 24/7 y tu proyecto queda limpio:

```bash
pm2 start ntsx --name api -- run --with express examples/express-api.ts
pm2 list
curl http://localhost:3000/
pm2 stop api       # → el node_modules original vuelve a su sitio
```

## ¿Cómo funciona?

```
ntsx run --with chalk -e "..."
        │
        ▼
┌─ 1. hash del workspace + deps ───────────────┐
│   ~/.cache/ntsx/<workspaceHash>/<depsHash>/  │
├─ 2. ¿ya instalado? ──► sí → skip npm install ┤
│   no → package.json + npm install (aislado)   │
├─ 3. aparta TU node_modules (`.bak` temporal) ─┤
│   y crea el symlink a las deps efímeras       │
├─ 4. ejecuta: .ts→tsx · .js→node · eval→tsx ──┤
│   (o `--eval-runtime node` para node nativo)  │
└─ 5. ¡SIEMPRE restaura TU node_modules! ───────┘
```

**Integridad garantizada**: tu `node_modules` real se aparta (`.ntsx-<ts>.bak`), se enlaza el caché
y al terminar (incluso ante señal) se restaura. Nunca se destruye. **Los symlink huérfanos de un
crash se auto-curan** en la siguiente corrida.

> Segunda corrida en adelante: **instantánea** (el caché ya las tiene).

## Gestión del caché

```bash
ntsx cache stats            # workspaces + tamaño
ntsx cache dir              # imprime la ruta absoluta del caché
ntsx cache clean            # pide confirmación
ntsx cache clean --force    # borra sin piedad
ntsx cache prune            # limpia elementos huérfanos del caché
```

```
~/.cache/ntsx/                # en Windows: %USERPROFILE%\.cache\ntsx
  <workspaceHash>/            # aísla por proyecto (nunca mezcla proyectos)
    <depsHash>/               # aísla por conjunto de deps
      node_modules/
```

## Comandos y opciones

Usa `ntsx --help` para ver los comandos, `ntsx <comando> --help` para sus opciones y
`ntsx --version` (o `ntsx -V`) para consultar la versión instalada.

### `ntsx run`

Ejecuta un script o código inline. Los archivos TypeScript usan `tsx`; los archivos JavaScript
usan Node.

| Opción | Descripción |
|--------|-------------|
| `-w, --with <pkg>` | Agrega una dependencia efímera; se puede repetir |
| `-e, --eval <code>` | Ejecuta código inline en vez de un archivo |
| `--eval-runtime <tsx\|node\|bun>`, `--er` | Runtime para inline/script; por defecto `tsx` |
| `--bun [version]` | Usa Bun (implica `--er bun`). Opcionalmente fija/descarga versión (`--bun`, `--bun 1.2.3`, `--bun latest`) |
| `--bun-args <flags>` | Reenvía flags/subcomandos a Bun (install/run/check/lint/fmt/...). Repetible |
| `--tsx-args <flags>` | Pasa flags a `tsx`; se puede repetir |
| `--node-args <flags>` | Pasa flags a Node; se puede repetir |
| `--npm-args <flags>` | Pasa flags a `npm install`; se puede repetir |
| `-d, --debug` | Muestra los pasos internos |
| `--node <version>` | Selecciona versión exacta, major o `system`, `latest` o `lts` |
| `<script> [args...]` | Ejecuta el script y le pasa sus argumentos |
| `-- [args...]` | Separa los argumentos del eval inline de las opciones del runner |

Las descargas de Node muestran el progreso real de `curl` o `wget`; la instalación de dependencias conserva la salida de progreso propia de npm.

```bash
# Dependencias repetibles con las formas larga y corta
ntsx run --with chalk -w zod -e "import c from 'chalk'; console.log(c.green('hola'))"

# Eval con alias largo; tsx es el runtime predeterminado
ntsx run --eval "console.log('hola')"
ntsx run --eval-runtime tsx -e "const x: number = 1; console.log(x)"

# Usar Bun (TS/JS nativo). --er es alias de --eval-runtime
ntsx run --er bun -e "console.log(Bun.version)"
ntsx run --bun -e "console.log('bun runtime')"
ntsx run --bun 1.2.3 -e "console.log(Bun.version)"   # descarga/fija versión de Bun

# Si ya descargaste una versión de Bun antes, `--er bun` reutiliza la más reciente en caché
ntsx run --er bun app.ts

# Con --with en Bun, ntsx usa el instalador propio de Bun (bun install)
ntsx run --er bun --with zod -e "import {z} from 'zod'; console.log(z.string().parse('ok'))"

# Comandos nativos de Bun (check/lint/fmt/test/...)
ntsx run --er bun --bun-args "check" app.ts
ntsx run --er bun --bun-args "lint" .
ntsx run --er bun --bun-args "fmt" .

# Usar Node nativo y pasarle flags
ntsx run --eval-runtime node --node-args "--trace-warnings --no-warnings" \
  -e "console.log(process.version)"

# Pasar opciones a tsx (por ejemplo, cargar un tsconfig o un archivo .env)
ntsx run --tsx-args "--tsconfig=tsconfig.custom.json --env-file=.env" -e "console.log('listo')"

# Pasar opciones de instalación a npm
ntsx run --with chalk --npm-args "--no-fund --no-audit" -e "console.log('listo')"

# Seleccionar Node por versión exacta, major, alias o instalación del sistema
ntsx run --node 26.15.0 app.js
ntsx run --node 26 app.js
ntsx run --node latest app.js
ntsx run --node lts app.js
ntsx run --node system --eval-runtime node -e "console.log(process.version)"

# Los argumentos después del script se pasan al script; para eval, usa --
ntsx run app.ts --name=Kreisler -h
ntsx run -e "console.log(process.argv)" -- --name=Kreisler -h
ntsx run --debug -e "console.log('depuración activa')"
```

### `ntsx lock`

Genera `<script>.lock` junto al script. `--with`/`-w` se puede repetir para registrar
dependencias; `--node` fija la versión de Node, y `--bun` / `--er bun` seleccionan Bun para instalar y registrar metadata.

```bash
ntsx lock --node 26.15.0 --with chalk -w zod app.js
ntsx lock --er bun --with zod app.ts
# Lockfile generated at app.js.lock
```

También se pueden leer dependencias, runtime y versión desde los metadatos del script (`@runtime {node|tsx|bun}`). Las opciones de la línea de comandos (`--node`, `--bun`, `--er`) tienen prioridad.

### `ntsx tool`

Ejecuta el binario de un paquete npm sin agregarlo al proyecto. Puedes usar `tool run` o la forma
posicional anterior; los argumentos después del nombre de la herramienta (incluidos `-h` y otras
opciones) se pasan a su ejecutable.

```bash
ntsx tool run prettier --write src/index.ts
ntsx tool prettier --write src/index.ts

# --node se puede indicar antes de la forma posicional o después de tool run
ntsx tool --node 26.15.0 prettier --write src/index.ts
ntsx tool run --node 26.15.0 prettier --write src/index.ts
```

### `ntsx cache`

| Comando | Descripción |
|---------|-------------|
| `ntsx cache dir` | Imprime la ruta absoluta del caché |
| `ntsx cache stats` | Muestra el número de workspaces y el tamaño |
| `ntsx cache clean` | Pide confirmación antes de borrar el caché |
| `ntsx cache clean --force` o `-f` | Borra el caché sin confirmación |
| `ntsx cache prune` | Elimina elementos incompletos o vacíos del caché |

```bash
ntsx cache dir
ntsx cache stats
ntsx cache clean
ntsx cache clean --force
ntsx cache clean -f
ntsx cache prune
```

## Metadatos del script

Los scripts pueden declarar dependencias, versión de Node y runtime en un bloque JSDoc marcado con
`@ntsx`:

```typescript
/**
 * @ntsx
 * @with chalk
 * @node {26.15.0}
 * @runtime {tsx}
 */

import chalk from 'chalk';
import axios from 'axios'
```

Y ejecutarse simplemente con: `ntsx run script.ts`

## ¿Cuándo NO usar ntsx?

`ntsx` brilla para **utilities à la carte**, no para frameworks de build con su propio scaffolding
(Astro, Vite, Angular, Next, Nuxt...). Para esos usa el toolkit oficial (`npm create <x>`).

> ✨ ntsx = 0 fricción en el **99% de los scripts**: cópialo en los snippets, sácalo en producción.

## Instalación

Linux (detecta x86_64/aarch64 y glibc/musl, y verifica el `SHA256SUMS` del release):

```bash
curl -fsSL https://raw.githubusercontent.com/itskreisler/ntsx/master/install.sh | sh
```

El instalador usa `/usr/bin` cuando tiene permisos y, si no, recurre a `~/.local/bin`. Para forzar la ruta del usuario (y que el instalador la añada al perfil del shell):

```bash
curl -fsSL https://raw.githubusercontent.com/itskreisler/ntsx/master/install.sh | sh -s -- --local-bin
```

Windows 10/11 (PowerShell; instala en `%USERPROFILE%\.local\bin` y añade esa ruta al PATH del usuario):

```powershell
irm https://raw.githubusercontent.com/itskreisler/ntsx/master/install.ps1 | iex
```

Ambos instaladores descargan el binario correspondiente del último GitHub Release y lo verifican contra el `SHA256SUMS` publicado. Al publicar un tag que coincida con `rust/Cargo.toml` (por ejemplo `v0.1.10`) se dispara el workflow, que compila Linux glibc (x86_64/aarch64), Linux musl (x86_64/aarch64) y Windows (x86_64/aarch64).

**Requisitos:** Linux (x86_64/aarch64) o Windows 10 versión 1809+ (x86_64/aarch64). Rust/Cargo solo es necesario para compilar desde fuente y ejecutar los tests.

## Stack

- Rust es la fuente de verdad del CLI y sus tests
- `install.sh` (Linux) e `install.ps1` (Windows) descargan y verifican el binario release correspondiente
- Suite Rust: `cargo test --manifest-path rust/Cargo.toml`

---

---

<div align="center">

MIT · hecho con ❤️ para los que tienen prisa

</div>