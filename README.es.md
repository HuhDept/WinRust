<p align="center"><img src="assets/logo.svg" alt="WinRust" width="140"></p>

<h1 align="center">WinRust</h1>

<p align="center"><b>Tu Windows, sin lo que sobra.</b><br>La barra de tareas, el Explorador de archivos, la búsqueda de archivos y el Administrador de tareas reescritos en Rust: nativos, pequeños y rápidos.</p>

<p align="center">
  <a href="https://github.com/Lemxy/WinRust/releases/latest"><img src="https://img.shields.io/github/v/release/Lemxy/WinRust?style=for-the-badge&logo=github&label=release&color=B7410E" alt="Última versión"></a>
  <a href="https://github.com/Lemxy/WinRust/releases"><img src="https://img.shields.io/github/downloads/Lemxy/WinRust/total?style=for-the-badge&label=downloads&color=0078D4" alt="Descargas"></a>
  <a href="https://github.com/Lemxy/WinRust/actions/workflows/build.yml"><img src="https://img.shields.io/github/actions/workflow/status/Lemxy/WinRust/build.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=build" alt="Compilación"></a>
  <a href="https://discord.gg/5H4r7kBsxP"><img src="https://img.shields.io/badge/Discord-join-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Discord"></a>
</p>
<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D4?style=flat-square" alt="Windows 10 | 11 x64">
  <img src="https://img.shields.io/badge/made%20with-Rust-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/no-.NET%20%C2%B7%20Electron-6E5494?style=flat-square" alt="Sin .NET ni Electron">
  <img src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-555?style=flat-square" alt="Licencia">
  <a href="https://github.com/Lemxy/WinRust/stargazers"><img src="https://img.shields.io/github/stars/Lemxy/WinRust?style=flat-square&logo=github&color=E3B341" alt="Estrellas"></a>
</p>

<p align="center">
  <a href="https://github.com/Lemxy/WinRust/releases/latest"><b>⬇ Descargar WinRust.exe</b></a> ·
  <a href="#instalar">Instalar</a> ·
  <a href="#qué-se-instala">Qué incluye</a> ·
  <a href="#comunidad">Comunidad</a> ·
  <a href="https://discord.gg/5H4r7kBsxP">Discord</a>
</p>

<p align="center"><a href="README.md">English</a> | <a href="README.ru.md">Русский</a> | <a href="README.ja.md">日本語</a> | <a href="README.pt-BR.md">Português (Brasil)</a> | <a href="README.zh.md">简体中文</a> | <b>Español</b></p>

![La barra de WinRust con su menú de configuración, tema Ruby](docs/screenshots/taskbar.webp)

> [!WARNING]
> **Lee esto primero.** WinRust desactiva la búsqueda de Windows, oculta la barra de tareas y puede quitar al Explorador como shell. El exe no está firmado digitalmente, así que SmartScreen te mostrará una advertencia. Antes de instalar se crea un punto de restauración, pero pruébalo primero en un equipo de repuesto o en una máquina virtual.
>
> **Descárgalo solo desde [GitHub Releases](https://github.com/Lemxy/WinRust/releases).** WinRust no tiene sitio web: `winrust.com` no es nuestro.

## Por qué WinRust

<table>
<tr>
<td width="33%" valign="top">⚡ <b>Rápido</b><br>Una ventana de carpeta se abre en 60 ms en lugar de 420 ms, y una búsqueda en toda la unidad C: tarda 45 ms (<a href="#rendimiento">mediciones</a>).</td>
<td width="33%" valign="top">🪶 <b>Ligero</b><br>Todo el shell ocupa 46 MB de memoria; explorer.exe ocupaba 366 MB.</td>
<td width="33%" valign="top">🦀 <b>Nativo</b><br>Programas Win32 pequeños: sin .NET ni Electron.</td>
</tr>
<tr>
<td width="33%" valign="top">↩️ <b>Reversible</b><br>Cada valor se guarda antes de cambiarlo y se restaura al desinstalar. Un botón lo quita todo.</td>
<td width="33%" valign="top">🎨 <b>A tu manera</b><br>Ocho estilos (Ruby, Terminal, Dock flotante, Windows 98 y más), cualquier color, la barra en cualquier borde, y la interfaz en English, Русский, 日本語, Português, 简体中文 o Español.</td>
<td width="33%" valign="top">💬 <b>En comunidad</b><br>Ayuda, ideas y configuraciones en inglés y ruso en <a href="https://discord.gg/5H4r7kBsxP">Discord</a>.</td>
</tr>
</table>

## Capturas

| Ejecutar (Win+R) | Administrador de archivos |
|---|---|
| ![Cuadro Ejecutar con comandos recientes](docs/screenshots/run.webp) | ![rust-explorer, tema Ruby](docs/screenshots/explorer.webp) |

**Administrador de tareas** (interfaz en ruso)

![Administrador de tareas](docs/screenshots/task-manager.webp)

## Instalar

1. Descarga `WinRust.exe` desde la [última versión](https://github.com/Lemxy/WinRust/releases/latest) (Windows 10/11, x64).
2. Ejecútalo como administrador.
3. Elige **Rápida (recomendada)** y pulsa **Instalar**: búsqueda, Administrador de tareas, la barra, Configuración, análisis de disco y el visor de fotos; no se quita nada y el Explorador se queda como está. O elige **Personalizada (avanzada)** para marcar tú los componentes, incluido `rust-explorer` (reemplaza el shell del Explorador de Windows; también es el interruptor **Reemplazar el Explorador** detrás del engranaje de la fila de topbar) y los extras. Se instalan en el orden correcto; si uno falla o se omite, los demás siguen, y la última página muestra cada componente con su resultado.

**Pruébalo antes:** sin nada instalado, la primera página tiene **Probar 15 minutos sin instalar**: la barra, Inicio y la configuración rápida se ejecutan desde una carpeta temporal, después se cierran y vuelve la barra de tareas de Windows. No se instala nada.

La búsqueda de Windows es opcional: en un Windows recortado (por ejemplo, una imagen LTSC aligerada sin el servicio Windows Search) ese paso se omite con una advertencia en vez de hacer fallar la instalación.

Si UAC pide la contraseña de **otro administrador**, los ajustes por usuario (entradas de inicio, tareas programadas, perfil de PowerShell, permisos de búsqueda) siguen yendo al usuario que tiene la sesión iniciada, no al administrador que escribiste. Si el instalador no puede saber quién es, se detiene antes de cambiar nada.

**Actualizaciones automáticas:** tras la primera instalación, una tarea programada `WinRust-update` (se ejecuta como SYSTEM, sin aviso de UAC) comprueba la última versión al arrancar y una vez al día. Descarga el nuevo `WinRust.exe` (y cualquier programa que una versión publique por separado) y comprueba cada archivo con un manifiesto firmado con la clave del proyecto (una versión alterada o sin firmar se rechaza); después, el nuevo `WinRust.exe` reemplaza los programas instalados que difieren de los que trae. Solo se reemplazan archivos que ya están instalados. Un programa en ejecución pasa a la nueva versión la próxima vez que se inicia (al iniciar sesión o al reiniciar). Registro: `%ProgramData%\plugin-launcher\install.log` (líneas `autoupdate:`). Para desactivarlas, deshabilita la tarea `WinRust-update` en el Programador de tareas; **Quitar WinRust** la elimina.

**Actualización manual:** descarga el nuevo `WinRust.exe` desde la página de versiones, ejecútalo como administrador y pulsa **Actualizar** en la tarjeta Rápida (reinstala lo instalado y añade lo que falta), o usa Personalizada. Un `rust-explorer` ya instalado sigue marcado. Tus ajustes y los valores originales de Windows guardados se conservan.

El instalador está en inglés. En su esquina hay una lista desplegable de idiomas: English, Русский, 日本語, Português (Brasil), 简体中文, Čeština (los textos sin traducción al checo se muestran en inglés) y Español. La misma lista está detrás del engranaje de la barra (**Configuración de la barra → Idioma**), y rust-settings la tiene en su página Personalización (**Idioma de la interfaz**). La elección se guarda en `%ProgramData%\WinRust\lang.txt` (`en`, `ru`, `ja`, `pt`, `zh`, `cs`, `es`); todos los programas de WinRust en ejecución cambian en menos de un segundo, sin reiniciar (una ventana que crea algunos textos al abrirse, como menús o encabezados de columna, los muestra en el nuevo idioma la próxima vez que se abre). Sin `lang.txt`, WinRust usa el idioma de Windows: un Windows en español (cualquier país) arranca en español.

## Quitar

- **Quitar WinRust** en la primera página del instalador lo deshace todo: vuelven la búsqueda de Windows, la barra de tareas, el Explorador y los servicios.
- Sin el instalador (por ejemplo, si el antivirus lo borró): **Configuración → Aplicaciones → Aplicaciones instaladas → WinRust → Desinstalar** hace lo mismo que Quitar WinRust.
- Un plugin cada vez: `plugin-launcher uninstall <plugin>` (consulta [Línea de comandos](#línea-de-comandos)).
- **Si la pantalla se queda sin barra de tareas o sin escritorio:** pulsa Ctrl+Alt+Supr → Administrador de tareas → Ejecutar nueva tarea → `explorer.exe`, luego abre el instalador y pulsa Quitar WinRust.

Al desinstalar, `rust-explorer` restaura los valores de inicio de los servicios y el umbral de agrupación de svchost guardados antes de la instalación. Los servicios cuyo tipo de inicio se cambió también vuelven al estado (en ejecución o detenido) registrado antes del cambio. Las instalaciones antiguas solo pueden restaurar los valores que guardaron.

## Qué se instala

| Plugin | Qué obtienes | Qué cambia en Windows |
|---|---|---|
| **rust-search** | Búsqueda de archivos en todas las unidades NTFS, Alt+Espacio. Con topbar, Win+R abre su modo Ejecutar: historial, autocompletado de carpetas (Tab), Ctrl+Mayús+Enter ejecuta como administrador. Win+S también abre la búsqueda. Filas instantáneas encima de los archivos: una calculadora (`2+2*2`, Enter copia), herramientas y ajustes de Windows por su nombre, `kill <nombre>` cierra un programa, los comandos de tus mods. La **tienda de mods** está fijada arriba en Inicio (o escribe `mods`): mods de la comunidad en el lenguaje de mods de WinRust (atajos, comandos de búsqueda, temporizadores, reacciones a ventanas / batería / portapapeles, widgets en la barra, expansiones de texto; aislados, con los permisos a la vista antes de instalar), marcados **✓ Revisado por un moderador** cuando están revisados y firmados ([crea el tuyo](mods/README.md)) | Desactiva el servicio Windows Search, bloquea SearchHost.exe, oculta el cuadro de búsqueda de la barra de tareas |
| **rtaskmgr-win32** | Administrador de tareas (Ctrl+Mayús+Esc lo abre) | `taskmgr.exe` se redirige a él (el archivo del sistema no se toca). También instala el limpiador de disco **rs-du**. La página **Velocidad** tiene interruptores opcionales y reversibles: perfiles Juego / Trabajo (detienen servicios en segundo plano, cierran lanzadores o apps de sincronización y los vuelven a iniciar; con Juego activo, los programas en segundo plano que mantienen ocupado un núcleo pasan al modo de eficiencia), vaciar la caché en espera de la memoria (ahora o automáticamente mientras topbar se ejecuta), bloquear los procesos del menú Inicio de Windows, los widgets y Vínculo móvil, un solo `winget upgrade` semanal en lugar de los actualizadores de terceros, exclusiones de Defender para cachés de compilación y bibliotecas de juegos, NTFS más rápido (sin fechas de último acceso, sin nombres 8.3), un archivo hosts que bloquea anuncios, menos trabajo en segundo plano (apps de la Store fuera del segundo plano, sin compartir actualizaciones entre equipos, sin retraso de inicio) y desactivar la seguridad basada en virtualización / integridad de memoria (juegos más rápidos, kernel menos protegido; pregunta antes). **Inicio** también muestra las tareas de inicio de sesión / arranque y los servicios de terceros que arrancan solos, con cuánto retrasó cada uno los últimos arranques (el propio registro de arranque de Windows). **Qué va lento** muestra el tiempo de los controladores (DPC/interrupciones), las ventanas que no responden, el disco lento y los tiempos de arranque. Al desinstalar se revierte todo |
| **topbar** | Una barra al estilo de Windows 11: ventanas, reloj, volumen, menús, notificaciones emergentes sin el Explorador; Buscar, Vista de tareas y el engranaje se pueden ocultar; un campo de búsqueda ancho, tamaño del texto y un botón de teclado táctil. Opciones nuevas: la fila de apps centrada; cada barra con solo las ventanas de su monitor; vistas previas al hacer clic con varias ventanas; ImprPant que captura una región; sin selección al pasar el ratón en Alt+Tab ni banner de la tienda. Un clic en una notificación muestra su texto completo, y la lista de redes tiene un botón de VPN. | Oculta la barra de tareas original. También instala **reshell** (atajos: Win+Ctrl+1/2/3 y Win+\` cambian de escritorio (Win+1..9 abren los botones de apps de la barra), Win+D muestra el escritorio, Win+I abre Configuración, Win+E el administrador de archivos; recupera la barra de tareas si la barra se cae), **rs-du** y un bloque en tu perfil de PowerShell (`zoxide`, `grep`=rg, `ll`=eza, `cat`=bat; no hace nada si faltan). El engranaje (o **Configuración de la barra** en el menú contextual de la barra) abre una ventana de ajustes con secciones a la izquierda: Tema y colores (el estilo, cualquier color de la barra y de las ventanas de WinRust, la opacidad de la barra), Aspectos guardados (guarda tus propios aspectos y cambia entre ellos), Posición y tamaño (borde inferior / superior / izquierdo / derecho, ocultación automática, tamaño de la barra, de los iconos y del texto), Botones de la barra (centrados o a la izquierda como en Windows 10, Inicio en la esquina izquierda, qué botones se muestran), Ventanas y notificaciones (ajuste, mosaico, una barra en cada monitor, Alt+Tab), Idioma y Restablecer; los cambios se aplican al momento y el teclado también funciona (flechas, Enter, Tab, Esc). Los botones de apps se reordenan arrastrándolos. Además: Inicio agrupa las apps por su carpeta del menú Inicio (las fijadas quedan arriba y el resto sigue en la lista); con el campo de búsqueda ancho, escribes directamente en él y los resultados se abren encima; widgets integrados de CPU y memoria; la barra de cada monitor adicional puede mostrar sus propios iconos de la bandeja; un clic central mientras arrastras una ventana la envía al siguiente monitor. |
| **rust-explorer** | Un administrador de archivos con pestañas, y en el panel izquierdo la Papelera de reciclaje del escritorio, WSL y OneDrive; Abrir en Terminal / VS Code; opcionalmente todas las carpetas en una sola ventana; copia archivos a teléfonos y desde ellos. | Las carpetas y unidades se abren en él; **el Explorador deja de ser el shell** (vuelve solo si topbar falla). En instalaciones nuevas, ajusta el tipo de inicio de InventorySvc y DoSvc y el umbral de agrupación de svchost, cuando sus valores se pueden guardar. Su propio copiador (varios archivos a la vez en SSD, sin búfer para archivos grandes, progreso en la línea de estado) y en el menú contextual **Comprimir en ZIP** (todos los núcleos) / **Extraer aquí** (ZIP y 7z), con nuestro propio motor ZIP; un `.zip` se abre como una carpeta (explorar, copiar fuera, abrir archivos desde él). "Mostrar en la carpeta" desde otros programas selecciona el archivo (en las carpetas habituales: Descargas, Documentos, Escritorio, Imágenes, Música, Vídeos y las fijadas, también cuando no hay ninguna ventana abierta); los botones atrás / adelante del ratón funcionan; clic derecho en el escritorio para ocultar o escalar sus iconos y su texto, o para Configuración de pantalla y Personalizar; los menús del escritorio y de las carpetas también abren cmd o PowerShell como administrador en esa carpeta; los teléfonos y cámaras aparecen en Dispositivos portátiles (explorar, abrir archivos). Requiere topbar |
| **rust-explorer-app** | Solo el administrador de archivos rust-explorer, junto a la barra de tareas normal de Windows ("WinRust Explorer" en Inicio); no necesita topbar. En Personalizada, dentro de Extras | Nada, aparte del archivo y un acceso directo |
| **wiztree** | Un mapa del uso del disco ("WinRust Disk" en Inicio) | Nada, aparte del archivo y un acceso directo |
| **photoview** | Un visor de fotos rápido | Lo añade a "Abrir con" (no pasa a ser el predeterminado) |
| **rust-settings** | Configuración en Rust: pantalla (resolución, frecuencia de actualización), sonido (volumen), plan de energía y espacio en las unidades, volumen y dispositivo por app, luz nocturna, disposición de pantallas arrastrando, adaptadores de red, Wi-Fi en cada adaptador (contraseña u 802.1X), VPN y proxy, punto de acceso móvil (nombre, contraseña), Bluetooth, aplicaciones, Windows Update, limpieza de disco, tema, acerca de. La página **Menú contextual** desactiva lo que los programas añaden a ese menú (reversible, se aplica cuando se reinicia el administrador de archivos). Transferencia de archivos por Bluetooth, datos recibidos y enviados por adaptador, y programas con tamaño y fecha de instalación. | Nada, aparte del archivo y un acceso directo. Win+I y los menús de la barra abren esta ventana en lugar de la Configuración de Windows (solo algunas páginas poco comunes siguen abriendo las del sistema) |
| **debloat** | Desactiva: telemetría, diagnósticos, Copilot, Recall, anuncios de Inicio, Edge en segundo plano | Servicios y directivas del registro; los valores anteriores se guardan y se restauran al desinstalar. **Solo por línea de comandos:** `install debloat --yes` |
| **purge** | Quita el software incluido que sobra, como hace Tiny11: Clipchamp, Noticias, El tiempo, las superposiciones de Xbox, Teams, Cortana, Widgets, Skype y más, además de tareas de telemetría | **IRREVERSIBLE, no se puede deshacer.** Las apps se quitan para todos los usuarios y de la imagen; la Store, Configuración, Inicio y los runtimes se quedan. Ejecuta `purge.exe` primero: solo hace la lista. **Solo por línea de comandos:** `install purge --yes` (OneDrive y Edge: `purge.exe --apply --onedrive --edge`) |

Cada cambio es reversible: al desinstalar se restauran los valores que había antes.

## Estilos

El engranaje del extremo izquierdo de la barra abre **Configuración de la barra**; un estilo elegido en su página **Tema** se aplica al momento a la barra, al administrador de archivos (rust-explorer) y a la ventana de búsqueda (Alt+Espacio):

| Estilo | Aspecto |
|---|---|
| **Normal** | El azul de Windows 11, la barra abajo |
| **Terminal** | Verde sobre negro, Consolas, esquinas rectas |
| **Dock flotante** | Una barra en forma de píldora en el centro; las ventanas maximizadas ocupan toda la pantalla, el dock se aparta por encima de ellas y vuelve en el borde inferior |
| **Mosaico** | Una barra fina arriba, acento ámbar, redondeada como Normal; "Organizar las ventanas en mosaico" pone las ventanas abiertas una al lado de otra |
| **Camino blanco** | Marfil claro con dorado: triángulos low-poly tenues, algunos trazados en dorado, detrás de la barra, sus paneles y rust-settings |
| **Ruby** | Granate intenso con un acento rubí brillante: un degradado suave de arriba abajo con un brillo ligero, detrás de la barra y sus paneles |
| **Windows 98** (BETA) | Gris clásico con acento azul marino, esquinas rectas, Tahoma. Solo colores, esquinas y fuente: todavía sin biseles 3D |
| **Windows 7** (BETA) | Azul de cristal estilo Aero con texto blanco |

La ventana de ajustes también fija la posición de la barra (abajo, arriba, a la izquierda o a la derecha: una barra lateral solo muestra iconos y los paneles se abren a su lado), el tamaño de los iconos y la ocultación automática. Ctrl+Alt+T organiza en mosaico las ventanas abiertas.

La elección se guarda en `%ProgramData%\WinRust\style.txt`.

## Rendimiento

Mediciones puntuales en un solo equipo (Windows 11 IoT Enterprise 10.0.26300, RTX 4060 Laptop, NTFS). Tómalas como órdenes de magnitud, no como cifras de laboratorio.

| Qué | Windows | WinRust | Diferencia |
|---|---|---|---|
| Búsqueda de archivos (rust-search en todo C: frente a `dir /s` en una carpeta) | 8.340 ms | 45 ms | **185×** · 99,5 % más rápido |
| Lo mismo frente a `Get-ChildItem -Recurse` | 16.200 – 28.600 ms | 45 ms | **360–636×** · 99,7–99,8 % más rápido |
| Abrir una ventana de carpeta (rust-explorer, mediana de 5 ejecuciones) | 420 ms | 60 ms | **7×** · 86 % más rápido |
| Memoria del shell (topbar + rust-explorer + rs-shell + reshell frente a explorer.exe) | 366 MB | 46 MB | **8×** · 87 % menos |
| Lo mismo, más el índice de búsqueda (53 MB) | 366 MB | 99 MB | **3,7×** · 73 % menos |
| Tamaño del binario del administrador de archivos (ahora con ZIP y 7z dentro) | 3.280 KB | 1.179 KB | **2,8×** · 64 % más pequeño |
| Tamaño del binario del administrador de tareas | 5.791 KB | 954 KB | **6×** · 84 % más pequeño |
| CPU de la barra en reposo (topbar tras la optimización, % de un núcleo) | 0,00–0,10 % (explorer) | 0,05–0,10 % | a la par con el Explorador |
| Copiar 5.000 archivos pequeños, ~160 MB (rust-explorer: IFileOperation, el motor del Explorador, frente a su propio copiador) | 16,3 s | 2,3 s | **7×** · 86 % más rápido |
| Copiar un archivo de 1 GB (lo mismo) | 0,58 s | 0,60 s | igual |
| Comprimir esos mismos 5.000 archivos en ZIP (`Compress-Archive` frente a Comprimir en ZIP de rust-explorer) | 48,4 s | 0,75 s | **64×** · 98 % más rápido |

En resumen: **entre un 64 y un 99 % más rápido o más pequeño en las pruebas de tamaño y velocidad, igual en CPU en reposo y al copiar un archivo grande.** Matices: rs busca en un índice MFT ya construido (y paga por ello 53 MB de memoria), mientras que `dir` y PowerShell recorren el disco desde cero; explorer.exe seguía ejecutándose con sus ventanas durante la prueba, así que la ganancia de memoria está un poco sobrestimada; no se compararon la búsqueda de Windows ni el Administrador de tareas original. Las pruebas de copia y de ZIP (`cargo test -p rust-explorer --release bench -- --ignored`) fueron ejecuciones únicas sobre datos recién escritos, así que ambos lados leyeron de la caché de memoria; nuestro ZIP salió algo más grande (0,9 MB frente a 0,7 MB) porque cada archivo se comprime en su propio núcleo.

### Carga en segundo plano

Los programas que quedan en ejecución, antes y después de la reescritura basada en eventos de la v0.5.7, en el mismo equipo: tiempo de CPU usado durante 60 s de escritorio en reposo (el `TotalProcessorTime` del proceso), memoria privada y handles abiertos. "Antes" es la versión que estaba instalada justo antes de la reescritura.

| Programa | CPU en reposo antes | CPU en reposo después | Memoria privada antes | después | Handles antes | después |
|---|---|---|---|---|---|---|
| topbar | 6,3 ms/s (0,63 % de un núcleo) | 0,5 ms/s (0,05 %) | 9,2 MB | 7,7 MB | 459 | 426 |
| rs-launcher (Alt+Espacio, oculto) | 6,3 ms/s (0,63 %) | 0 | 12,7 MB | 1,4 MB | 800 | 110 |
| rs-shell | 2,1 ms/s (0,21 %) | 0 | 1,2 MB | 1,3 MB | 95 | 102 |
| rs (servicio del índice de búsqueda) | 0 | 0,26 ms/s | 59,6 MB | 56,7 MB | 70 | 70 |

Qué cambió: la barra sigue los eventos de ventanas en lugar de listar todas las ventanas dos veces por segundo, y dibuja su fondo una sola vez en lugar de en cada fotograma; rs-launcher ya no actualiza la lista completa de procesos cada 2 s; rs-shell dejó de lanzar reg.exe y de tomar instantáneas de procesos. La fila de CPU en reposo de la tabla anterior se midió de otra forma, antes de este trabajo.

## Comunidad

<p align="center">
  <a href="https://discord.gg/5H4r7kBsxP"><img src="https://img.shields.io/badge/Discord-WinRust%20community-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Discord" height="42"></a>
</p>
<p align="center">Preguntas, ayuda, ideas y tus configuraciones: habla con otros usuarios y con el desarrollador, en inglés y en ruso.</p>

- **¿Encontraste un error o quieres una función?** [Abre un issue](https://github.com/Lemxy/WinRust/issues/new). Indica tu versión de Windows y qué plugins tienes instalados; si se trata del instalador, adjunta el final de `%ProgramData%\plugin-launcher\install.log`. Puedes escribir en inglés o en ruso.
- **Los pull requests son bienvenidos.** Un arreglo o una función por PR, compilado y probado (`cargo test --workspace`). Los PR grandes que mezclan muchos cambios son difíciles de revisar y se cierran.
- **Las traducciones** viven en el código: los macros `t!` / `tf!` de `common/`. Un idioma nuevo significa añadirlo ahí y a cada texto.

---

## Para desarrolladores

### Estructura
```
src/            el instalador (plugin-launcher.exe)
  main.rs         la tabla de plugins PLUGINS: nombre, textos, pareja instalar/desinstalar, icono
  install/        qué cambia cada plugin y cómo se deshace (un archivo por plugin)
  cli.rs, ui.rs   la línea de comandos y la ventana; ambas llaman a las mismas funciones de instalación
common/         winrust-common: cambio de idioma (t!/tf!), estilos y paletas de la interfaz, lector de la salida de reg.exe, lector de la MFT de NTFS
plugins/        el código de cada plugin, cada uno en su propio crate
ReShell/        reshell (atajos del escritorio, red de seguridad de topbar), viene con topbar
payload.txt     los exe que se incrustan en el instalador y dónde los deja la compilación
payload/        esos exe una vez compilados (no están en git)
scripts/        compilación, actualización, publicación
```
Todo es un único workspace de cargo (un `Cargo.lock`, todos los exe en `target\release`). `plugins/rust-search` y `plugins/chrome-rs` se compilan aparte porque necesitan `panic = "unwind"` (consulta `Cargo.toml`).

### Añadir un idioma
`t!("русский", "english", ja: "日本語", pt: "português", zh: "中文", es: "español")` y `tf!(…)` devuelven cada texto en el idioma actual (sin `ja:`/`pt:`/`zh:`/`es:`, esos idiomas muestran el inglés). Los idiomas son el enum `Lang` de `common/src/lib.rs`.

### Compilar
Necesita Windows x64 y Rust estable (1.85+) con la toolchain MSVC.
```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1
```
Resultado: `target\release\plugin-launcher.exe`, con todos los plugins dentro. Cierra antes cualquier instalador abierto. Tests: `cargo test --workspace` (y `cargo test` en `plugins\rust-search`). El CI ejecuta lo mismo en cada push (`.github/workflows/build.yml`).

| Script | Qué hace |
|---|---|
| `build-all.ps1` | todo: plugins → `payload\` → instalador |
| `build-plugins.ps1` | solo los plugins → `payload\` (sin recompilar el instalador) |
| `update-plugin.ps1 <plugin>` | recompila y reinstala un plugin instalado sin recompilar el instalador (pide administrador por UAC) |
| `user-mode.ps1`, `dev-update.ps1` | modo desarrollador: ejecuta topbar, rust-explorer, rs-shell y reshell desde `%LOCALAPPDATA%` encima del Explorador y los cambia sin administrador |
| `bench.ps1` | las pruebas de rendimiento de la búsqueda y del Administrador de tareas |
| `publish.ps1`, `release.ps1` | commit y push; versión en GitHub con `WinRust.exe` |

### Línea de comandos
Desde una terminal **con permisos de administrador**:
```
plugin-launcher list
plugin-launcher install <plugin>... --yes (uno o más nombres, o `all` para los componentes predeterminados; sin --yes solo muestra las advertencias)
plugin-launcher update <plugin>|all        (reinstala desde payload\ junto al exe)
plugin-launcher uninstall <plugin>
plugin-launcher rollback --yes           (lo quita todo)
plugin-launcher try [minutos]            (la barra durante 15 min desde una carpeta temporal y después todo como estaba)
plugin-launcher autoupdate               (una comprobación de actualizaciones ahora: lo que ejecuta la tarea WinRust-update)
```

Para incluir `rust-explorer` en una instalación masiva nueva, ejecuta `plugin-launcher install all rust-explorer --yes`. Si `topbar` ya está instalado, puedes instalar `rust-explorer` por separado.
Varios plugins en un mismo comando se instalan en el orden de la tabla (topbar antes que rust-explorer); si uno falla, los demás siguen. Códigos de salida: 0 éxito, 1 error (al menos un plugin falló), 2 argumentos incorrectos o falta `--yes`. Sin argumentos se abre la ventana. Registro de instalación: `%ProgramData%\plugin-launcher\install.log`.

### Compatibilidad con el escritorio nativo

Para los fondos de pantalla animados (wallpaper engines) y los organizadores de escritorio que necesitan el escritorio del
Explorador de Windows, la superposición admite un [modo de escritorio nativo](docs/native-desktop.md) opcional.
Mantiene la barra de tareas y las herramientas de WinRust mientras Windows se encarga de los iconos y los menús del escritorio.

### Añadir un plugin
1. Un crate en `plugins/<nombre>`, añadido a `members` en el `Cargo.toml` raíz.
2. Una línea en `payload.txt`.
3. `src/install/<nombre>.rs` con una pareja instalar/desinstalar (y una línea `mod` en `src/install/mod.rs`). Guarda los valores originales antes de cambiar nada, para que la desinstalación pueda restaurarlos.
4. Una entrada en `PLUGINS` (`src/main.rs`). La ventana, su altura y la línea de comandos la recogen solas.

## Licencia

Con licencia [MIT](LICENSE-MIT) o [Apache-2.0](LICENSE-APACHE), a tu elección.

---

<p align="center">
  <img src="assets/logo.svg" alt="" width="42"><br>
  <sub>Hecho con Rust · <a href="https://discord.gg/5H4r7kBsxP">Discord</a> · <a href="https://github.com/Lemxy/WinRust/issues/new">Informar de un error</a> · Dale una estrella al repositorio si WinRust te ayuda</sub>
</p>
