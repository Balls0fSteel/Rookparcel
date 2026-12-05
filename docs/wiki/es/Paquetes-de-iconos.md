*Esta página es una traducción de [Icon packs](Icon-packs). La página en inglés es la versión de referencia.*

# Paquetes de iconos

Un paquete de iconos sustituye todos o parte de los iconos de la barra de herramientas, de los estados de los torrents y de las listas de Rookparcel por sus propias imágenes. Esta página explica cómo instalar y elegir un paquete, y cómo crear uno.

*Nuevo en 1.2.100, todavía no en una versión publicada.*

## Qué cambia un paquete

| Programa | Qué puede sustituir un paquete |
|---|---|
| Windows | la barra de herramientas, los estados de los torrents (la lista, la pestaña Trackers, el icono de red de la barra de estado), la lista de categorías, las pestañas de detalles, la lista de páginas de Preferencias y los iconos de los menús |
| Linux y los BSD (GTK) | la barra de herramientas, los estados de los torrents, la lista de categorías, las pestañas de detalles y la lista de páginas de Preferencias |
| macOS | los estados de los torrents, la barra lateral y la barra de herramientas cuando el paquete tiene iconos para ella; los menús y las páginas de Preferencias conservan los símbolos del sistema |
| Interfaz web | nada: tiene sus propios temas ([Interfaz web](Interfaz-web)) |

Las banderas de la pestaña Pares y el icono del programa Rookparcel no forman parte de los paquetes. Un paquete no tiene que sustituirlo todo: un icono que no tiene sigue siendo el integrado.

## Instalar un paquete

1. Abra la carpeta donde Rookparcel guarda sus ajustes: **Archivo > Perfiles > Abrir carpeta del perfil** mientras se ejecuta el perfil predeterminado, o consulte [Dónde guarda Rookparcel sus archivos](Dónde-guarda-Rookparcel-sus-archivos).
2. Cree allí una carpeta llamada `icons`, si no existe.
3. Descomprima el paquete en ella, de modo que su carpeta (por ejemplo `bold-1-2`) quede directamente dentro de `icons`.

| Programa | La carpeta `icons` |
|---|---|
| Windows | `%APPDATA%\Rookparcel\icons`; junto a `rookparcel.exe` en modo portátil |
| Linux y los BSD | `~/.config/rookparcel/gtk/icons` |
| macOS | `~/Library/Application Support/Rookparcel/mac/icons` |

Todos los [perfiles](Perfiles) usan los paquetes de esta única carpeta, y las ventanas remotas ([Control remoto](Control-remoto)) muestran los iconos elegidos en este equipo.

## Elegir un paquete

Elija el paquete en **Opciones > Preferencias > Interfaz > Iconos** (en macOS **Rookparcel > Preferencias > Interfaz**). **Integrados** son los iconos propios de Rookparcel. El cambio se ve al instante, sin reiniciar. La lista muestra cada paquete con el nombre que le da su `pack.ini`, y se vuelve a leer cada vez que se abren las Preferencias.

Si la carpeta del paquete elegido ha desaparecido cuando Rookparcel arranca, se usan los iconos integrados y la pestaña **Registro** explica el motivo. Una imagen que no se puede usar (vea los límites más abajo) también se nombra allí, y en su lugar se muestra su icono integrado.

## Paquetes de la página de versiones

Cada versión en [GitHub](https://github.com/Balls0fSteel/Rookparcel/releases) trae dos paquetes junto a los programas:

- `rookparcel-icon-pack-bold-<version>.zip`, **Bold 1.2**: los iconos de la barra de herramientas de Rookparcel 1.2.98 y anteriores.
- `rookparcel-icons-<version>.zip`, **Built-in (copy)**: todos los iconos integrados con la estructura de un paquete, claros y oscuros, en todos los tamaños. Parta de él para crear su propio paquete.

## Crear un paquete

Un paquete es una carpeta de archivos PNG. Su nombre es el ID del paquete: de 1 a 40 caracteres entre `a` y `z`, `0` y `9` y `-`. Dentro:

```text
icons/my-pack/
  pack.ini
  toolbar/24/start.png        the toolbar
  toolbar-dark/24/start.png   the toolbar in a dark theme (optional)
  states/16/seeding.png       the torrent, tracker and network states
  states-dark/16/seeding.png
  ui/16/all-torrents.png      the categories, tabs, Preferences pages and menus
  ui-dark/16/all-torrents.png
```

- **Tamaños.** El número de la carpeta es el tamaño en píxeles. Los iconos integrados existen en 16, 20, 24 y 32 píxeles (los de la barra de herramientas también en 48). Rookparcel toma el tamaño que necesita; si el paquete no lo tiene, reduce la imagen mayor más próxima o, si no hay, amplía la mayor de las menores. Un solo juego de 32 píxeles sirve de forma aceptable para todas las escalas de pantalla; los tamaños pequeños por separado se ven más nítidos.
- **Oscuro.** Las carpetas `-dark` se usan cuando la ventana es oscura ([Modo oscuro](Modo-oscuro)). Un icono sin imagen oscura usa la clara en ambos casos.
- **Nombres.** Cada archivo lleva el ID del icono, que figura más abajo. Los demás archivos se dejan como están.
- **`pack.ini`** (opcional) describe el paquete, con un `clave=valor` por línea:

  ```ini
  name=My Pack
  author=Your name
  version=1.0
  license=CC BY 4.0
  url=https://example.org/my-pack
  ```

  Sin `name`, se muestra el nombre de la carpeta.

Lo más fácil es partir del paquete **Built-in (copy)**: cambie el nombre de su carpeta y su `name`, sustituya las imágenes que quiera cambiar y borre las que deje como están.

### Límites

Rookparcel lee con cuidado los archivos de un paquete, porque pueden venir de cualquiera:

- Archivos PNG de como máximo 256 por 256 píxeles y 1 MB cada uno, como máximo 600 archivos y 16 MB por paquete.
- Color de 8 bits: RGBA, RGB, escala de grises, con o sin transparencia, o paleta. Los PNG de 16 bits y los entrelazados no se leen: guárdelos con 8 bits por canal y sin entrelazado.
- Los vínculos (accesos directos, vínculos simbólicos, uniones) dentro del paquete no se siguen.

### Los ID de los iconos

![Todos los iconos con su ID](images/icon-pack-ids.png)

`toolbar/` (11): `add-torrent`, `add-url`, `create-torrent`, `remove`, `start`, `pause`, `stop`, `queue-up`, `queue-down`, `preferences`, `rss`

`states/` (24): `downloading`, `force-downloading`, `seeding`, `force-seeding`, `downloading-metadata`, `force-downloading-metadata`, `checking-files`, `checking-resume-data`, `queued-checking`, `queued-resume-checking`, `queued-download`, `queued-seed`, `paused-incomplete`, `paused-complete`, `stopped-incomplete`, `stopped-complete`, `moving`, `error`, `tracker-not-contacted`, `tracker-working`, `tracker-updating`, `tracker-error`, `network-ok`, `network-no-incoming`

`ui/` (70): `all-torrents`, `downloading`, `completed`, `active`, `inactive`, `suspicious`, `labels`, `rss`, `general`, `trackers`, `peers`, `pieces`, `files`, `speed`, `logger`, `appearance`, `directories`, `connection`, `bandwidth`, `bittorrent`, `queueing`, `scheduler`, `web-ui`, `advanced`, `disk`, `gaming`, `add-torrent`, `add-url`, `create-torrent`, `remote`, `preferences`, `about`, `power`, `open-folder`, `force-start`, `start`, `pause`, `stop`, `queue-up`, `queue-down`, `queue-top`, `queue-bottom`, `remove`, `delete-data`, `recheck`, `reannounce`, `set-location`, `download-limit`, `upload-limit`, `new-label`, `remove-label`, `properties`, `add-feed`, `refresh`, `download`, `priority-high`, `priority-normal`, `priority-low`, `skip`, `select-all`, `clear-selection`, `website`, `check-updates`, `notices`, `import`, `window`, `edit`, `feed-disabled`, `no-label`, `lock`

`states/` y `ui/` tienen ambos un `downloading`: el primero es el estado de un torrent en la lista, el segundo la categoría **Descargando**.

## Skins de µTorrent

Los skins de µTorrent 2.2.1 (`toolbar.bmp`, `tstatus.bmp`) no se leen. Está prevista una herramienta que convierta uno en un paquete.
