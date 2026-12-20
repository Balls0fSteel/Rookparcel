*Esta página es una traducción de [Keyboard shortcuts](Keyboard-shortcuts). La página en inglés es la versión de referencia.*

# Atajos de teclado

Esta página enumera los atajos de teclado de la versión de Windows de Rookparcel, y después los de la versión GTK, la aplicación de macOS y la interfaz web. La mayoría están escritos también junto a sus elementos de menú.

## Ventana principal (Windows)

| Teclas | Qué hacen |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>O</kbd> | **Archivo > Añadir torrent...** |
| <kbd>Ctrl</kbd>+<kbd>U</kbd> | **Archivo > Añadir torrent desde URL...** (si hay un enlace magnet o una dirección web en el portapapeles, se rellena) |
| <kbd>Ctrl</kbd>+<kbd>N</kbd> | **Archivo > Crear nuevo torrent...** |
| <kbd>Ctrl</kbd>+<kbd>P</kbd> | **Opciones > Preferencias** |
| <kbd>Ctrl</kbd>+<kbd>G</kbd> | **Opciones > Guía de configuración** |
| <kbd>Ctrl</kbd>+<kbd>L</kbd> | **Archivo > Bloquear Rookparcel**: oculta todas las ventanas de Rookparcel hasta que se escriba el PIN de bloqueo (vea [Bloquear Rookparcel](Bloquear-Rookparcel)) |
| <kbd>Ctrl</kbd>+<kbd>F</kbd> | Pasa al cuadro de búsqueda de la barra de herramientas (cuando la barra de herramientas se muestra). En la pestaña Archivos, pasa en cambio al cuadro de filtro de la pestaña Archivos. |
| <kbd>Ctrl</kbd>+<kbd>A</kbd> | Selecciona todos los torrents de la lista. En la pestaña Archivos, selecciona los archivos que muestra el filtro. |
| <kbd>Ctrl</kbd>+<kbd>S</kbd> | **Iniciar** los torrents seleccionados |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> | **Pausa** de los torrents seleccionados |
| <kbd>Ctrl</kbd>+<kbd>T</kbd> | **Detener** los torrents seleccionados |
| <kbd>Del</kbd> | **Quitar** los torrents seleccionados |
| <kbd>Shift</kbd>+<kbd>Del</kbd> | **Quitar y > Borrar datos**: quita los torrents y borra sus archivos |
| <kbd>Enter</kbd> | **Propiedades** de los torrents seleccionados (en la lista de torrents) |
| <kbd>Shift</kbd>+<kbd>F10</kbd> o la tecla de menú | Abre el menú contextual bajo la fila enfocada |
| <kbd>Alt</kbd>+<kbd>F4</kbd> | Cierra la ventana. Con **Cerrar a la bandeja** activado (el valor predeterminado), Rookparcel sigue ejecutándose en la bandeja. |

Con **Confirmar al borrar torrents** activado en Preferencias, <kbd>Del</kbd> y <kbd>Shift</kbd>+<kbd>Del</kbd> preguntan primero. **Archivo > Salir** no tiene atajo; vea [Bandeja, notificaciones e inicio](Bandeja-notificaciones-e-inicio).

*<kbd>Ctrl</kbd>+<kbd>G</kbd> y la Guía de configuración son novedad de la 1.1.62, el cuadro de filtro de la pestaña Archivos de la 1.1.56 y <kbd>Ctrl</kbd>+<kbd>L</kbd> de la 1.2.54.*

Atajos del ratón que los acompañan:

- Al hacer doble clic en un torrent que ha terminado, se abre su carpeta; al hacerlo en uno que no ha terminado, se abre **Propiedades**.
- En la pestaña Archivos, al hacer doble clic en un archivo o pulsar <kbd>Enter</kbd> sobre él, se abre.

En el árbol de carpetas de la pestaña Archivos, <kbd>Right</kbd> o <kbd>+</kbd> abre la carpeta enfocada, y <kbd>Left</kbd> o <kbd>-</kbd> la cierra; en un archivo o en una carpeta cerrada, <kbd>Left</kbd> pasa a la carpeta que lo contiene. En la lista de torrents y en las pestañas de detalles, al escribir las primeras letras de un nombre se selecciona la siguiente fila cuyo nombre empieza por ellas, como en el Explorador; haga una pausa de un segundo para empezar de nuevo. *Las teclas de carpeta y la escritura son novedad de la 1.2.21.*

En la próxima versión para Windows, pulse Tab para llegar a **General** y use las flechas para cambiar de campo. Ctrl+C copia el valor del campo activo. Ctrl+Mayús+C copia todos los campos que contienen datos con sus etiquetas.

## El cuadro de búsqueda y el filtro de la pestaña Archivos

| Teclas | En el cuadro de búsqueda de la barra de herramientas | En el cuadro de filtro de la pestaña Archivos |
|---|---|---|
| <kbd>Escape</kbd> | Vacía el cuadro y pasa a la lista de torrents | Vacía el cuadro y pasa a la lista de archivos |
| <kbd>Enter</kbd> | Con **Filtrar torrents** elegido, pasa a la lista. Con una fuente de búsqueda elegida, busca en ella. | Pasa a la lista de archivos |
| <kbd>Ctrl</kbd>+<kbd>A</kbd> | Selecciona el texto del cuadro | Selecciona el texto del cuadro (<kbd>Ctrl</kbd>+<kbd>F</kbd> también lo hace) |
| <kbd>Alt</kbd>+<kbd>Down</kbd> | Abre el menú desplegable del cuadro (fuentes, **Administrar fuentes...**) | |

Mientras escribe en cualquiera de los dos cuadros, <kbd>Del</kbd> y <kbd>Ctrl</kbd>+<kbd>A</kbd> editan el texto, no la lista. Vea [Buscar torrents](Buscar-torrents) y [Detalles y archivos del torrent](Detalles-y-archivos-del-torrent).

## Ventana Añadir nuevo torrent

En la lista de archivos de la ventana Añadir nuevo torrent:

| Teclas | Qué hacen |
|---|---|
| <kbd>Space</kbd> | Marca o desmarca los archivos y carpetas seleccionados |
| <kbd>Right</kbd> o <kbd>+</kbd> | Abre la carpeta enfocada |
| <kbd>Left</kbd> o <kbd>-</kbd> | Cierra la carpeta enfocada; en un archivo o en una carpeta cerrada, <kbd>Left</kbd> pasa a su carpeta superior |
| <kbd>Enter</kbd> | Abre o cierra la carpeta enfocada |
| Letras | Seleccionan la siguiente fila cuyo nombre empieza por ellas |
| <kbd>Ctrl</kbd>+<kbd>F</kbd> | Pasa al cuadro **Filtrar archivos** que hay sobre la lista, con su texto seleccionado |

En el cuadro de filtro, <kbd>Enter</kbd> pasa a la lista y <kbd>Escape</kbd> vacía el cuadro; con el cuadro vacío, <kbd>Escape</kbd> cierra la ventana como **Cancelar**. *El cuadro de filtro y la escritura son novedad de la 1.2.21.*

Vea [Añadir torrents](Añadir-torrents).

## Preferencias y otras ventanas

| Teclas | Qué hacen |
|---|---|
| <kbd>F1</kbd> en Preferencias | Muestra la ayuda del ajuste enfocado a su lado, y en el panel de ayuda bajo las páginas |
| <kbd>Escape</kbd> | Cierra un diálogo como **Cancelar**. En la Guía de configuración es **Omitir**. |
| <kbd>Tab</kbd>, <kbd>Enter</kbd>, <kbd>Escape</kbd> en la ventana Buscar torrents | Pasan entre sus controles, actúan sobre el enfocado, la cierran |

La ayuda de Preferencias aparece también como cuadro emergente cuando se apunta a un ajuste. En la ventana principal, un elemento de menú o un botón de la barra de herramientas al que se apunta se describe en la barra de estado. *Estos textos de ayuda son novedad de la 1.1.57.*

Vea [Referencia de preferencias](Referencia-de-preferencias).

## Teclas de menú

Se puede llegar a todos los menús con <kbd>Alt</kbd> y la letra subrayada, como en otros programas de Windows: <kbd>Alt</kbd>+<kbd>A</kbd> para **Archivo**, <kbd>Alt</kbd>+<kbd>O</kbd> para **Opciones**, <kbd>Alt</kbd>+<kbd>Y</kbd> para **Ayuda**, y después la letra subrayada de un elemento.

En la próxima versión, pulse <kbd>Alt</kbd>+<kbd>A</kbd> y luego <kbd>E</kbd> para abrir **Exportar/Importar**. Pulse <kbd>E</kbd> para exportar una copia de seguridad o <kbd>I</kbd> para importarla.

## Programador y lectores de pantalla

En la próxima versión de escritorio y de la interfaz web, active el programador en **Preferencias > Programador**. Pulse <kbd>Tab</kbd> para llegar a la tabla. Elija una hora con las flechas. <kbd>Inicio</kbd> y <kbd>Fin</kbd> llevan a la primera y a la última hora del día. Pulse <kbd>Espacio</kbd> para cambiar de modo. Los lectores de pantalla pueden leer el día, la hora y el modo.

## Versión GTK (Linux, BSD)

La versión GTK tiene estos atajos:

| Teclas | Qué hacen |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>O</kbd> | **Añadir torrent...** |
| <kbd>Ctrl</kbd>+<kbd>U</kbd> | **Añadir torrent desde URL...** |
| <kbd>Ctrl</kbd>+<kbd>N</kbd> | **Crear nuevo torrent...** |
| <kbd>Ctrl</kbd>+<kbd>F</kbd> | Pasa al cuadro de búsqueda |
| <kbd>Ctrl</kbd>+<kbd>P</kbd> | **Preferencias** |
| <kbd>Ctrl</kbd>+<kbd>G</kbd> | **Guía de configuración** |
| <kbd>Ctrl</kbd>+<kbd>L</kbd> | **Bloquear Rookparcel**. Funciona en todas las ventanas de Rookparcel (Preferencias, Propiedades, Añadir nuevo torrent y las demás), no solo en la ventana principal. *Novedad de la 1.2.76; antes, no hacía nada mientras había un diálogo abierto.* |
| <kbd>Ctrl</kbd>+<kbd>Q</kbd> | **Salir**: cierra Rookparcel, también cuando la ventana se cerraría a la bandeja |
| <kbd>Ctrl</kbd>+<kbd>S</kbd> | **Iniciar** los torrents seleccionados |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> | **Pausa** de los torrents seleccionados |
| <kbd>Ctrl</kbd>+<kbd>T</kbd> | **Detener** los torrents seleccionados |
| <kbd>Delete</kbd> | **Quitar** |
| <kbd>Shift</kbd>+<kbd>Delete</kbd> | Quitar y borrar los datos |
| <kbd>Ctrl</kbd>+<kbd>A</kbd> | Selecciona todos los torrents; en la pestaña Archivos, los archivos que muestra su filtro |
| <kbd>Enter</kbd> en la lista de torrents | **Propiedades** |
| <kbd>F1</kbd> en Preferencias | Muestra la ayuda del ajuste enfocado |
| <kbd>Escape</kbd> | Vacía el cuadro de búsqueda o el filtro de la pestaña Archivos; cierra los diálogos |

En qué se diferencia de Windows:

- Iniciar, Pausa, Detener, Propiedades y Quitar tienen las mismas teclas que en Windows.
- <kbd>Ctrl</kbd>+<kbd>F</kbd> pasa al cuadro de filtro de la pestaña Archivos cuando el foco está en la pestaña Archivos, como en Windows.
- En el árbol de carpetas de la pestaña Archivos, <kbd>Right</kbd> y <kbd>Left</kbd> abren y cierran carpetas como en Windows.
- <kbd>Ctrl</kbd>+<kbd>Q</kbd> cierra el programa; en Windows no hay atajo para salir.
- Las teclas de la ventana Añadir nuevo torrent son las mismas que en Windows.

## macOS

En la próxima aplicación para Mac, <kbd>Espacio</kbd> marca o desmarca los archivos y carpetas seleccionados en **Añadir nuevo torrent**.

La aplicación de macOS usa <kbd>⌘</kbd> (Comando) donde Windows usa <kbd>Ctrl</kbd>, y las teclas propias del Mac donde difieren. Los atajos están escritos junto a los elementos de menú en la barra de menús.

| Teclas | Qué hacen |
|---|---|
| <kbd>⌘</kbd>+<kbd>,</kbd> | **Rookparcel > Preferencias** |
| <kbd>⌘</kbd>+<kbd>G</kbd> | **Rookparcel > Guía de configuración** |
| <kbd>⌘</kbd>+<kbd>H</kbd> | Oculta Rookparcel (<kbd>⌥</kbd>+<kbd>⌘</kbd>+<kbd>H</kbd> oculta las demás aplicaciones) |
| <kbd>⌘</kbd>+<kbd>Q</kbd> | **Salir de Rookparcel**, también cuando la ventana se cerraría a la barra de menús |
| <kbd>⌘</kbd>+<kbd>O</kbd> | **Archivo > Añadir torrent...** |
| <kbd>⌘</kbd>+<kbd>U</kbd> | **Archivo > Añadir torrent desde URL...** |
| <kbd>⌘</kbd>+<kbd>N</kbd> | **Archivo > Crear nuevo torrent...** |
| <kbd>⌘</kbd>+<kbd>L</kbd> | **Archivo > Bloquear Rookparcel** |
| <kbd>⌘</kbd>+<kbd>W</kbd> | **Archivo > Cerrar ventana**: con **Cerrar a la bandeja** activado, Rookparcel sigue ejecutándose en la barra de menús |
| <kbd>⌘</kbd>+<kbd>A</kbd> | **Edición > Seleccionar todo**: todos los torrents de la lista, o el texto de un cuadro |
| <kbd>⌘</kbd>+<kbd>F</kbd> | **Edición > Buscar...**: pasa al cuadro de búsqueda de la barra de herramientas; en la pestaña Archivos, a su cuadro de filtro |
| <kbd>⌥</kbd>+<kbd>⌘</kbd>+<kbd>T</kbd> | **Visualización > Mostrar barra de herramientas** |
| <kbd>⌃</kbd>+<kbd>⌘</kbd>+<kbd>S</kbd> | **Visualización > Mostrar barra lateral** (la lista de categorías) |
| <kbd>⌃</kbd>+<kbd>⌘</kbd>+<kbd>F</kbd> | **Visualización > Entrar en pantalla completa** |
| <kbd>⌘</kbd>+<kbd>S</kbd> | **Torrent > Iniciar** |
| <kbd>⇧</kbd>+<kbd>⌘</kbd>+<kbd>P</kbd> | **Torrent > Pausa** |
| <kbd>⌘</kbd>+<kbd>T</kbd> | **Torrent > Detener** |
| <kbd>⌘</kbd>+<kbd>⌫</kbd>, o <kbd>⌫</kbd> en la lista | **Torrent > Quitar** |
| <kbd>⌥</kbd>+<kbd>⌘</kbd>+<kbd>⌫</kbd> | **Torrent > Quitar y borrar datos**: quita los torrents y borra sus archivos |
| <kbd>⌘</kbd>+<kbd>I</kbd>, o <kbd>Return</kbd> en la lista | **Torrent > Propiedades** |
| <kbd>⌘</kbd>+<kbd>M</kbd> | **Ventana > Minimizar** |

En qué se diferencia de Windows:

- Preferencias es <kbd>⌘</kbd>+<kbd>,</kbd>, como en otras aplicaciones del Mac, no <kbd>Ctrl</kbd>+<kbd>P</kbd>.
- Quitar es <kbd>⌘</kbd>+<kbd>⌫</kbd> (Suprimir), y Propiedades <kbd>⌘</kbd>+<kbd>I</kbd>.
- El menú contextual de la lista de torrents tiene los mismos elementos que el menú **Torrent**; también se abre con clic mientras se mantiene pulsada Control.
- **Edición** tiene los habituales Deshacer, Cortar, Copiar y Pegar para los cuadros de texto.

*La aplicación nativa de macOS es novedad de la 1.2.19.*

## Interfaz web

En la lista de torrents de la interfaz web (haga clic primero en la lista para que tenga el teclado):

| Teclas | Qué hacen |
|---|---|
| <kbd>Up</kbd>, <kbd>Down</kbd>, <kbd>Page Up</kbd>, <kbd>Page Down</kbd>, <kbd>Home</kbd>, <kbd>End</kbd> | Mueven la selección |
| <kbd>Shift</kbd> con esas teclas | Amplía la selección |
| <kbd>Ctrl</kbd> con esas teclas | Mueve el foco sin cambiar la selección |
| <kbd>Ctrl</kbd>+<kbd>Space</kbd> | Añade la fila enfocada a la selección, o la quita |
| <kbd>Space</kbd> | **Pausa** de los torrents seleccionados |
| <kbd>Delete</kbd> | **Quitar** |
| <kbd>Shift</kbd>+<kbd>Delete</kbd> | Quitar y borrar los datos |
| <kbd>Ctrl</kbd>+<kbd>A</kbd> | Selecciona todos los torrents |
| <kbd>Shift</kbd>+<kbd>F10</kbd> o la tecla de menú | Abre el menú contextual |
| <kbd>Escape</kbd> | Cierra un menú abierto |

En otras partes de la interfaz web:

| Teclas | Qué hacen |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>P</kbd> | Abre **Preferencias** (no mientras la ventana Añadir o Propiedades está abierta) |
| <kbd>Escape</kbd> en el cuadro de filtro | Lo vacía y pasa a la lista |
| <kbd>Enter</kbd> en el cuadro de filtro | En la ventana Añadir: pasa a la lista |
| <kbd>F1</kbd> en Preferencias | Lleva el foco a la ayuda para poder desplazarse por el texto. Vuelva a pulsar F1 para regresar al ajuste |
| <kbd>Ctrl</kbd>+<kbd>Enter</kbd> en Preferencias | **Aceptar** |
| <kbd>Enter</kbd> en el campo de valor de la página Avanzado | Establece el valor |
| <kbd>Escape</kbd> en Preferencias | La cierra como **Cancelar** |
| <kbd>Up</kbd>, <kbd>Down</kbd>, <kbd>Home</kbd>, <kbd>End</kbd> en la lista de páginas de Preferencias | Pasan de una página a otra |
| <kbd>Ctrl</kbd>+<kbd>Enter</kbd> en Propiedades del torrent | **Aceptar** (<kbd>Enter</kbd> solo añade una línea en el cuadro de trackers) |

En la pestaña Archivos y en la lista de archivos de la ventana Añadir:

| Teclas | Qué hacen |
|---|---|
| <kbd>Up</kbd>, <kbd>Down</kbd>, <kbd>Home</kbd>, <kbd>End</kbd> | Mueven el foco (con <kbd>Shift</kbd>, amplían la selección) |
| <kbd>Right</kbd>, <kbd>Left</kbd> | En el árbol de carpetas: abren o cierran una carpeta; en un archivo o en una carpeta cerrada, <kbd>Left</kbd> pasa a la carpeta superior, y <kbd>Right</kbd> en una carpeta abierta pasa a su primera entrada |
| <kbd>Space</kbd> | En la ventana Añadir: marca o desmarca los archivos y carpetas seleccionados |
| Letras | Seleccionan la siguiente fila cuyo nombre empieza por ellas |
| <kbd>Ctrl</kbd>+<kbd>F</kbd> | Pasa al cuadro de filtro |
| <kbd>Ctrl</kbd>+<kbd>A</kbd> | En la pestaña Archivos: selecciona los archivos a la vista |
| <kbd>Escape</kbd> en el cuadro de filtro | Lo vacía (en la ventana Añadir, cierra la ventana cuando ya está vacío) |
| <kbd>Enter</kbd> en el cuadro de filtro | Pasa a la lista |

En un Mac, <kbd>Command</kbd> funciona allí donde la interfaz web dice <kbd>Ctrl</kbd>. Los atajos propios de su navegador pueden quedarse antes con algunas teclas. Vea [Interfaz web](Interfaz-web).
