*Esta página es una traducción de la página en inglés [First start and the Setup Guide](First-start-and-the-Setup-Guide). Si hay diferencias, la página en inglés es la válida.*

# Primer inicio y la Guía de configuración

Esta página explica qué ocurre la primera vez que inicia Rookparcel: la Guía de configuración, una ventana breve con cinco preguntas, qué ajusta cada respuesta y cómo abrir la guía de nuevo más adelante.

*Nuevo en la 1.1.62.* Hasta la 1.1.40 no hay guía: Rookparcel se abre con sus ajustes predeterminados, y todo lo que sigue se ajusta en cambio en **Opciones > Preferencias**.

## Cuándo se abre la guía

La Guía de configuración se abre sola en el primer inicio de Rookparcel: cuando su archivo de ajustes todavía no tiene ningún ajuste. Eso ocurre en una instalación nueva, en una carpeta portátil nueva y en cada [perfil](Perfiles) nuevo. Se abre antes de la ventana principal, así que nada empieza a descargarse antes de que haya respondido. Un archivo de ajustes que existe pero no se puede leer no cuenta como primer inicio.

No se abre sola para quien ya usó una versión anterior: los ajustes ya existen. Ábrala desde el menú (más abajo).

![La primera página de la Guía de configuración](images/setup-guide.png)

## Moverse por la guía

Cada página tiene un título, «Paso 1 de 5» encima, un texto breve y sus ajustes. Los botones:

| Botón | Qué hace |
|---|---|
| **< Atrás** | la página anterior |
| **Siguiente >** | la página siguiente |
| **Finalizar** | guarda sus respuestas y cierra la guía |
| **Omitir** | cierra la guía y deja los ajustes como están. <kbd>Esc</kbd> y el botón de cierre de la ventana hacen lo mismo |

No se guarda nada hasta **Finalizar**, y **Finalizar** cambia solo las respuestas que usted cambió. Deje el ratón sobre un ajuste para ver qué hace; la ayuda también aparece debajo de los ajustes.

Después de **Finalizar** u **Omitir**, la guía no se vuelve a abrir sola.

## Página 1: Dónde van las descargas

Elija la carpeta donde se guardan las descargas nuevas.

| Ajuste | Significado |
|---|---|
| **Poner las nuevas descargas en:** | la carpeta de las descargas nuevas. La predeterminada es su carpeta Descargas; en una carpeta portátil es la carpeta `Downloads` que hay dentro de ella |
| **Mover las descargas completadas a:** | si está marcada, las descargas terminadas se mueven solas a la carpeta que hay junto a ella, de un disco rápido a uno grande, por ejemplo |

**Opciones > Preferencias > Carpetas** tiene más ajustes de carpetas. Consulte [Disco y almacenamiento](Disco-y-almacenamiento).

## Página 2: Su router

Cada conexión con un par ocupa un lugar en la tabla de conexiones de su router. Los routers antiguos y los equipos básicos de los proveedores de internet tienen tablas pequeñas; cuando una se llena, el router corta conexiones, ralentiza toda la casa o se reinicia.

**¿Qué router tiene?**

- **Moderno (comprado después de 2015 aproximadamente), o no estoy seguro:** los números normales de conexiones de Rookparcel.
- **Más antiguo, o el equipo básico del proveedor de internet:** menos conexiones: 100 en total, 40 por torrent y 8 nuevas por segundo.

La opción de un router más antiguo es un punto de partida. Puede cambiar estos números más adelante en **Opciones > Preferencias > Ancho de banda** y **Avanzado**. Si más adelante responde «moderno», se restablecen los números normales.

La misma página tiene **Mantener el ping bajo (limitar las velocidades automáticamente)**. Márquela si juega o hace llamadas mientras Rookparcel se ejecuta: mantiene las velocidades bajas mientras su línea está ocupada. Consulte [Mantener el ping bajo](Mantener-el-ping-bajo). También está en **Opciones > Preferencias > Juegos**.

## Página 3: Su conexión

*Nuevo en la 1.2.93.* Rookparcel llega a los pares por dos transportes, TCP y uTP. uTP cede el paso por sí solo cuando su navegación, sus llamadas o sus juegos necesitan la línea; TCP saca el máximo partido de las líneas muy rápidas.

**¿Qué tipo de conexión es esta?**

- **Hogar, oficina o móvil (4G/5G): uTP y TCP:** ambos transportes, como antes.
- **Fibra de 1 Gbit/s o más, o un servidor: solo TCP:** uTP se desactiva en ambos sentidos.

Lo que medimos (dos máquinas, una descarga, una conexión; consulte las [mediciones de uTP](https://github.com/Balls0fSteel/Rookparcel/blob/main/tools/utp-test/README.md)):

| Línea | uTP | TCP |
|---|---|---|
| una línea doméstica detrás de su router, a 55 ms | 79-80 MB/s | 61-69 MB/s |
| servidores en Alemania y Finlandia, 24-36 ms | 45-100 MB/s | 64-121 MB/s |
| servidores a 0.44 ms entre sí, 10 Gbit/s | 177-182 MB/s | 300-307 MB/s |
| una ruta que pierde el 0.1 % de sus paquetes | 1.7 MB/s | 13 MB/s |

A qué renuncia cada opción:

- **uTP y TCP:** en las líneas muy rápidas y en las que pierden paquetes, como algunos enlaces móviles y Wi-Fi, uTP es más lento que TCP. Si las descargas siguen lentas en una línea así, pruebe solo TCP.
- **Solo TCP:** los torrents ya no ceden el paso por sí solos al resto de su tráfico. Un límite de velocidad, o **Mantener el ping bajo** en **Opciones > Preferencias > Juegos**, lo hace en su lugar. Los pares que solo aceptan uTP no pueden conectarse.

**Opciones > Preferencias > BitTorrent > Activar uTP** lo cambia más adelante: desmarcada, es solo TCP.

## Página 4: Sus discos

**Usar E/S de disco inteligente** mantiene el equipo ágil mientras Rookparcel lee y escribe:

- las comprobaciones se ejecutan con la prioridad de disco en segundo plano del sistema;
- cada unidad se ajusta a su tipo (SSD, disco duro, recurso de red);
- las transferencias se ralentizan mientras un disco responde despacio.

El ajuste por unidad y, desde 1.3.15, las descargas al ritmo del disco están activos desde el principio. La casilla añade las comprobaciones suaves y la ralentización de las subidas mientras un disco está ocupado. Las comprobaciones tardan más mientras otra cosa usa el disco. **Opciones > Preferencias > Juegos** configura cada parte por separado. Consulte [Disco y almacenamiento](Disco-y-almacenamiento).

*Nuevo en 1.3.16:* **Descargar en orden mientras el disco esté demasiado lento**, en la misma página, es una casilla aparte y está desactivada al principio. Márquela si descarga a una tarjeta de memoria, una memoria USB o un disco duro: mientras el disco no dé abasto, las piezas llegan casi en orden, algo que esos discos escriben mucho más deprisa. Consulte [Disco y almacenamiento](Disco-y-almacenamiento#cuando-el-disco-está-ocupado).

## Página 5: Este equipo

Rookparcel puede iniciarse cuando usted inicia sesión y abrir los archivos `.torrent` y los enlaces `magnet:` desde su navegador y su administrador de archivos.

| Ajuste | Significado |
|---|---|
| **Iniciar Rookparcel al arrancar el sistema** | inicia Rookparcel cuando usted inicia sesión |
| **Asociar con archivos .torrent** | al hacer doble clic en un archivo `.torrent`, se abre en Rookparcel |
| **Asociar con enlaces magnet:** | al hacer clic en un enlace `magnet:` en el navegador, se abre en Rookparcel |

**Opciones > Preferencias > General** cambia esto más adelante. Consulte [Bandeja, notificaciones e inicio](Bandeja-notificaciones-e-inicio).

Esta página se omite donde no procede:

- **El instalador de Windows** ya preguntó por las asociaciones, así que una copia instalada muestra cuatro páginas en su primer inicio. La página aparece cuando abre la guía desde el menú.
- **Una ventana conectada a un `rookparcel-nox` remoto** muestra cuatro páginas cuando abre la guía desde el menú.
- **El Flatpak** muestra solo la casilla de inicio: el escritorio decide qué programa abre los archivos `.torrent` y los enlaces `magnet:`. Lo mismo ocurre en macOS donde Rookparcel no puede establecer las asociaciones por sí mismo (un perfil con nombre, o un binario suelto fuera de `Rookparcel.app`).

## Abrir la guía de nuevo

Elija **Opciones > Guía de configuración**, o pulse <kbd>Ctrl</kbd>+<kbd>G</kbd>. La guía muestra sus ajustes actuales, y **Finalizar** aplica las respuestas que cambió, igual que **Aceptar** en Preferencias.

## GTK y la interfaz web

- La versión GTK (Linux, los BSD) tiene la misma guía, con las mismas páginas, en el primer inicio de cada perfil y en **Opciones > Guía de configuración** (<kbd>Ctrl</kbd>+<kbd>G</kbd>).
- La aplicación de macOS también la tiene, en **Rookparcel > Guía de configuración** (<kbd>⌘</kbd>+<kbd>G</kbd>).
- `rookparcel-nox` y la interfaz web no tienen guía. Configúrelos en las Preferencias de la interfaz web: consulte [Interfaz web](Interfaz-web) y [Ejecutar rookparcel-nox](Ejecutar-rookparcel-nox).

## Después de la guía

Se abre la ventana principal. Próximos pasos:

- [Añadir torrents](Añadir-torrents)
- [La ventana principal](La-ventana-principal)
- [Conexión, puertos y cortafuegos](Conexión-puertos-y-cortafuegos), si las descargas siguen lentas
- [Referencia de preferencias](Referencia-de-preferencias), para todos los demás ajustes
