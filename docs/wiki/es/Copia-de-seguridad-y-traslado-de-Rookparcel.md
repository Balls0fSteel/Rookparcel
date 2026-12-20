*Esta es una traducción de la página en inglés [Backing up and moving Rookparcel](Backing-up-and-moving-Rookparcel). La página en inglés es la que prevalece.*

# Copia de seguridad y traslado de Rookparcel

Esta página explica cómo guardar los ajustes y la lista de torrents de Rookparcel en un solo archivo y cómo recuperarlos: tras reinstalar, en otro equipo, entre Windows, Linux y macOS, o entre la versión de la Microsoft Store y la versión normal de Windows. No incluye los archivos descargados, que siguen donde los guardó.

*Nuevo en la 1.3.54; aún no está en una versión publicada.*

## Qué contiene una copia

Una copia es un solo archivo zip. Contiene, del perfil que exporta:

- los ajustes, incluidas las [preferencias](Referencia-de-preferencias) y las opciones propias de la ventana;
- la lista de torrents: de cada torrent, su información `.torrent`, su estado (progreso, prioridades de archivo, detenido o en marcha, límites, trackers, etiqueta y tags, posición en la cola) y dónde están sus archivos;
- las fuentes y los filtros del [Descargador RSS](Descargador-RSS);
- las conexiones remotas ([Control remoto](Control-remoto));
- sus propios temas de la interfaz web y su propio archivo de filtro IP, si es el predeterminado;
- las estadísticas (**Ayuda > Estadísticas**) y el historial diario del [límite de transferencia](Límite-de-transferencia).

No incluye:

- los archivos descargados;
- las cachés que Rookparcel vuelve a crear (el estado de DHT, los datos de GeoIP, las listas de bloqueo y de trackers descargadas);
- los archivos que solo pertenecen al programa en marcha (el archivo de bloqueo);
- sus otros [perfiles](Perfiles) ni los archivos de `rookparcel-nox`. La exportación es del perfil en el que la ejecuta.

## Exportar una copia

1. Elija **Archivo > Exportar/Importar > Exportar copia de seguridad...**.
2. Decida sobre **Incluir contraseñas y claves**. Viene desactivada. Si la marca, las contraseñas y claves (por ejemplo la contraseña de la interfaz web, las de las conexiones remotas y la clave del ayudante de búsqueda) quedan en el zip en texto sin cifrar: cualquiera que tenga el archivo puede leerlas, así que guárdelo en un lugar seguro. Si no la marca, las escribe de nuevo tras la importación.
3. Haga clic en **Guardar...**, elija una carpeta y un nombre de archivo, y confirme. El archivo se llama algo como `Rookparcel-backup-<perfil>-<fecha>.zip`.
4. Rookparcel guarda primero el estado de los torrents («Guardando el estado de los torrents...») y luego escribe el zip. Un mensaje dice cuántos torrents guardó y dónde.

Exportar no detiene ni cambia nada: Rookparcel sigue funcionando.

### Los archivos del zip son texto

El zip se compone de archivos de texto sin formato que puede abrir y editar con cualquier editor de texto, de modo que una copia es fácil de revisar o reparar. `README.txt` dentro del zip explica (en inglés) qué es cada archivo y cómo editarlo. Las partes principales:

| En el zip | Qué es |
|---|---|
| `rookparcel-backup.ini` | qué es la copia: su versión, el sistema y la versión de Rookparcel de origen, el número de torrents |
| `README.txt` | una guía de los demás archivos (en inglés) |
| `settings/` | los ajustes, las fuentes RSS, las conexiones remotas, los temas |
| `library/` | las estadísticas y el historial del límite de transferencia |
| `torrents/` | de cada torrent, un archivo `.torrent` y un breve archivo de texto con su estado |

Si edita un archivo, Rookparcel lo nota al importar y lo dice, pero lo importa igualmente mientras el archivo sea válido.

## Importar una copia

1. Elija **Archivo > Exportar/Importar > Importar copia de seguridad...**.
2. En **¿Dónde está la copia de seguridad?**, elija dónde está:
   - **Un archivo de copia de seguridad (.zip)**, hecho por Rookparcel en Windows, Linux o macOS;
   - **La versión de Microsoft Store de Rookparcel en este equipo**, solo en la versión normal de Windows y cuando los archivos de la versión de la Store están allí (vea [La versión de Microsoft Store](#la-versión-de-microsoft-store) más abajo);
   - en la versión de la Store, **La versión normal de Windows (instalada con el instalador o desde el .zip)** u **Otro equipo o sistema**: muestran instrucciones para exportar primero.
3. Haga clic en **Elegir la copia de seguridad...** y elija el zip.
4. Rookparcel comprueba cada archivo. Si la copia está bien, verá qué es («Creada por Rookparcel ... en ..., ...: los ajustes y ... torrents») y las advertencias que haya, por ejemplo un archivo editado a mano o contraseñas que no se guardaron y que escribirá de nuevo. Léalas y continúe.
5. Si la copia viene de otro sistema, o de una unidad que ahora no está conectada, sigue una página sobre sus carpetas. Las carpetas de guardado de la copia aparecen en **En la copia de seguridad**; para cada una, elija una carpeta en **En este equipo** con **Examinar...**. Las carpetas que contiene la siguen. Si es una carpeta del mismo sistema que solo falta ahora, Rookparcel la conserva salvo que elija otra.
6. En **¿Cómo se debe importar?**, elija una de tres formas y haga clic en **Importar**:

| Opción | Qué hace |
|---|---|
| **Añadir sus torrents a esta lista** | Añade los torrents de la copia. Los ajustes de este perfil se quedan como están. Los torrents que ya están en la lista se omiten. |
| **Crear un perfil nuevo con la copia** | Crea un [perfil](Perfiles) nuevo con los ajustes y torrents de la copia y lo inicia en una ventana propia. Este perfil se queda como está. El nuevo está en **Archivo > Perfiles**. |
| **Reemplazar este perfil con la copia** | Reemplaza los ajustes y la lista de torrents de este perfil por los de la copia. Rookparcel se reinicia para hacerlo. Lo que este perfil tiene ahora se conserva en una carpeta llamada `before-restore-<fecha y hora>` junto a los archivos nuevos (en Windows, los archivos antiguos de la lista de torrents están en `state\before-restore-<fecha y hora>`). |

7. Rookparcel le pide confirmación y muestra las carpetas donde espera los archivos de los torrents. Tras la importación, Rookparcel comprueba los torrents con sus archivos antes de que continúen, como después de cualquier importación: los torrents grandes muestran **Comprobando** durante un rato.

Si no se puede terminar de reemplazar el perfil (por ejemplo porque un programa retiene un archivo), Rookparcel lo dice en el siguiente inicio y no cambia nada más hasta que termine. Cierre lo que pueda retener los archivos (un administrador de archivos, un análisis de copia de seguridad o antivirus) e inicie Rookparcel de nuevo. Tras una restauración, Rookparcel indica la carpeta con los archivos de antes.

## Cuando se rechaza una importación

Rookparcel comprueba toda la copia antes de cambiar nada. Si un archivo está dañado o no tiene sentido, la importación se rechaza y **no se cambia nada**. Un informe enumera cada problema con el archivo, la línea, la propia línea y lo que se esperaba.

1. Haga clic en **Copiar informe** para copiar el informe.
2. Abra el archivo del zip que nombra el informe y corrija la línea con cualquier editor de texto. Si no está seguro de cómo, dé el informe y el archivo a alguien, o a un asistente de IA, y pida las líneas corregidas. `README.txt` en el zip describe el formato.
3. Vuelva a poner el archivo corregido en el zip y ejecute de nuevo **Importar copia de seguridad...**.

Conserve una copia del zip original hasta que la importación funcione.

## Trasladar a otro equipo

1. En el equipo antiguo, elija **Archivo > Exportar/Importar > Exportar copia de seguridad...** y guarde el zip. Marque **Incluir contraseñas y claves** solo si quiere evitar escribirlas de nuevo y guardará el archivo en un lugar seguro.
2. Instale Rookparcel en el equipo nuevo ([Instalar Rookparcel](Instalar-Rookparcel)).
3. Copie el zip allí (una memoria USB, una carpeta compartida, un correo) y copie también sus archivos descargados.
4. En el equipo nuevo, elija **Archivo > Exportar/Importar > Importar copia de seguridad...** y siga los pasos anteriores. Elija **Reemplazar este perfil con la copia** para que el Rookparcel nuevo sea igual al antiguo, o **Añadir sus torrents a esta lista** para conservar sus ajustes.

Las copias de Windows, Linux y macOS funcionan entre sí. Si el sistema es distinto, o las carpetas no son las mismas en el equipo nuevo, la página de carpetas le deja indicar el nuevo lugar de cada carpeta de guardado. Ponga antes allí las descargas, o los torrents no tendrán nada que comprobar.

Para una copia que nunca cambia de sistema, también sirve copiar toda la carpeta de ajustes ([Dónde guarda Rookparcel sus archivos](Dónde-guarda-Rookparcel-sus-archivos#copia-de-seguridad)); una carpeta [portátil](Dónde-guarda-Rookparcel-sus-archivos#modo-portátil) se traslada copiándola.

## La versión de Microsoft Store

Si la edición de Microsoft Store crea primero el perfil, guarda sus propios ajustes y lista de torrents. Si se ejecutó primero la versión del instalador, la aplicación de la Store también puede ver los archivos existentes. Al desinstalar la aplicación, Windows elimina la carpeta privada de la Store situada en `%LOCALAPPDATA%\Packages\...\LocalCache\Roaming\Rookparcel`. **Exporte una copia antes de desinstalarla**, o los ajustes y la lista de torrents se pierden. Sus archivos descargados siguen donde están.

Para pasar de una versión a otra:

- **De la versión normal a la versión de la Store:** en la versión normal, elija **Archivo > Exportar/Importar > Exportar copia de seguridad...**. En la versión de la Store, elija **Archivo > Exportar/Importar > Importar copia de seguridad...** y el zip. Si elige **La versión normal de Windows (instalada con el instalador o desde el .zip)**, la versión de la Store explica estos pasos.
- **De la versión de la Store a la versión normal, en el mismo equipo:** cierre antes la versión de la Store (también desde el área de notificación). Luego, en la versión normal, elija **Archivo > Exportar/Importar > Importar copia de seguridad...** y **La versión de Microsoft Store de Rookparcel en este equipo**. No hace falta un zip: Rookparcel lee directamente los archivos de la versión de la Store y no los cambia. Si la versión de la Store tiene varios perfiles, elija el **Perfil**.
- **De la versión de la Store a otro equipo:** exporte un zip como arriba.

Elija **Reemplazar este perfil con la copia** para que una versión sea copia de la otra, o **Añadir sus torrents a esta lista** para conservar los ajustes propios de la versión.

## Para qué aún no hay copia

La interfaz web y `rookparcel-nox` aún no tienen exportación ni importación. Para ellos, copie la carpeta de ajustes ([Dónde guarda Rookparcel sus archivos](Dónde-guarda-Rookparcel-sus-archivos)).

## En otros sistemas

El menú es el mismo en la ventana GTK (Linux y los BSD) y en la aplicación de macOS: **Archivo > Exportar/Importar**. Los asistentes y diálogos siguen el aspecto de cada sistema.
