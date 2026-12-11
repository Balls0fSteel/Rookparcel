*Esta página es una traducción de la página inglesa [Disk and storage](Disk-and-storage). Si hay diferencias, prevalece la página en inglés.*

# Disco y almacenamiento

Esta página explica dónde pone Rookparcel las descargas y cómo las mueve, y cómo trata sus discos: la E/S de disco inteligente (comprobaciones suaves, ajuste según el tipo de unidad y ralentización mientras un disco está ocupado) y la caché de lectura del disco.

## Dónde van las descargas

En **Opciones > Preferencias > Carpetas**, en **Ubicación de los archivos descargados**:

| Ajuste | Significado |
|---|---|
| **Poner las nuevas descargas en:** | La carpeta donde se guardan los torrents nuevos, salvo que elija otra en la ventana Añadir nuevo torrent. |
| **Mover las descargas completadas a:** | Cuando un torrent termina de descargarse, sus archivos se mueven a la carpeta de debajo y sigue sembrando desde allí. |
| **Añadir la etiqueta del torrent** | Junto a la casilla anterior: un torrent terminado con etiqueta se mueve a una carpeta con el nombre de la etiqueta, dentro de la carpeta de las descargas completadas. |
| **Mover solo desde la carpeta de descarga predeterminada** | Mueve solo los torrents guardados en la carpeta de las descargas nuevas; los torrents que guardó en otro sitio se quedan donde están. Activado de forma predeterminada. |

La Guía de configuración pregunta por la carpeta de descargas en el primer inicio: vea [Primer inicio y la Guía de configuración](Primer-inicio).

La misma página también guarda copias de los archivos .torrent y los carga desde una carpeta vigilada (**Ubicación de los .torrent**): vea [Añadir torrents](Añadir-torrents).

### Mover las descargas completadas

1. Marque **Mover las descargas completadas a:** y elija la carpeta.
2. Marque **Añadir la etiqueta del torrent** si ordena por etiquetas, por ejemplo `D:\Done\Movies` para los torrents con la etiqueta «Movies». Un torrent sin etiqueta va directamente a la carpeta.
3. Decida sobre **Mover solo desde la carpeta de descarga predeterminada** (arriba).
4. Haga clic en **Aceptar**.

Se aplica a los torrents que terminen a partir de ahora; los que terminaron antes se quedan donde están. Mientras se mueven los archivos de un torrent, su estado muestra **Moviendo** y el **Registro** dice «moviendo la descarga completada a ...». Cuenta la etiqueta que tiene el torrent cuando termina, así que defina las etiquetas antes de que se complete la descarga.

### Mover un torrent usted mismo

Haga clic con el botón derecho en los torrents y elija **Avanzado > Establecer ubicación de descarga...** para elegir una carpeta y mover sus archivos allí. Los archivos con el mismo nombre que ya estén en esa carpeta se reemplazan. El elemento está en gris mientras el torrent ya se está moviendo. Un solo archivo de un torrent puede moverse con **Reubicar...** de la pestaña Archivos: vea [Detalles y archivos del torrent](Detalles-y-archivos-del-torrent).

### Cerrar mientras se mueven archivos

Si sale mientras se mueven archivos, la ventana de cierre espera a que terminen los movimientos, con su progreso, ya que detenerse a mitad podría dejar un torrent mitad en una carpeta y mitad en la otra. **Salir ahora** pregunta primero y dice qué deshará: los archivos del torrent se quedan en la carpeta antigua, lo copiado a la nueva se borra y usted puede moverlo de nuevo más tarde.

### Archivos incompletos y .!ut

*Nuevo en 1.2.63.* Con **Opciones > Preferencias > General > Añadir .!ut a los archivos incompletos** marcada (en **Al descargar**, desactivada de forma predeterminada), un archivo que aún se está descargando se guarda con `.!ut` después de su nombre, por ejemplo `film.mkv.!ut`. En cuanto todo el archivo se ha descargado y ha superado su comprobación, recibe su nombre normal, mientras el resto del torrent continúa.

- **Por qué:** los reproductores multimedia, los vigilantes de archivos y [Sonarr y Radarr](Sonarr-Radarr-y-Prowlarr) solo ven un archivo con su nombre real cuando está completo, de modo que nada abre ni importa medio archivo. Así nombra µTorrent los archivos sin terminar.
- **Activarla o desactivarla** renombra de inmediato los archivos de los torrents en ejecución, y los de los torrents detenidos cuando se inicien de nuevo.
- **Lo que nunca lo recibe:** los archivos vacíos, los archivos de relleno que llevan algunos torrents, un archivo cuyo nombre sería demasiado largo con el sufijo, y un archivo cuyo nombre con el sufijo es otro archivo o carpeta del mismo torrent (un torrent que contiene a la vez `x` y `x.!ut`): conserva su nombre simple. Un archivo que usted renombró en la pestaña Archivos recibe `.!ut` después de su nuevo nombre.
- **Pestaña Archivos:** **Abrir** y **Abrir carpeta contenedora** encuentran el archivo con su nombre `.!ut`. La interfaz web y su API muestran los nombres simples.
- **Un archivo que otro programa tiene abierto** (en Windows, por ejemplo un reproductor que no lo comparte) conserva su nombre actual hasta que pueda renombrarse. El Registro lo dice una vez, y Rookparcel lo intenta de nuevo cada 30 segundos aproximadamente y en el siguiente inicio. Mientras tanto el torrent sigue funcionando.
- **Un archivo existente nunca se sobrescribe.** Si `film.mkv` y `film.mkv.!ut` están en la carpeta, el archivo terminado se queda como `film.mkv.!ut`. El Registro lo dice una vez. Quite el otro archivo y luego pause y reanude el torrent para que se renombre.
- **Reubicar...** en la pestaña Archivos, para un archivo que aún no se ha descargado, toma el archivo al que apunta con el nombre que tenga allí: `film.mkv`, `film.mkv.!ut` o `film.mkv.!qB`. Ejecute **Forzar comprobación** para que se cuenten sus piezas.
- **Establecer ubicación de descarga** reemplaza un archivo del mismo nombre en la carpeta nueva, también un `film.mkv` que haya allí mientras el archivo que se mueve sigue siendo `film.mkv.!ut`. Un archivo que aún no se había descargado se toma de la carpeta nueva con cualquiera de esos nombres que tenga allí.

**Si viene de µTorrent o qBittorrent.** Esté la casilla marcada o no, un archivo que falta con su nombre esperado se busca con `.!ut` (el sufijo de µTorrent) y con `.!qB` (la opción «Añadir la extensión .!qB a los archivos incompletos» de qBittorrent). Un torrent [importado](Importar-desde-uTorrent-y-qBittorrent) o añadido de nuevo con **Guardar en** apuntando a su carpeta antigua continúa por tanto desde sus archivos parciales en lugar de empezar de cero. Después se renombran al nombre que les da Rookparcel: `.!ut` mientras están sin terminar con la casilla marcada, el nombre simple en caso contrario. La carpeta separada de qBittorrent para los archivos incompletos y sus carpetas `.unwanted` no se examinan.

**Quitar y > Borrar datos** borra un archivo `.!ut` o `.!qB` solo cuando contiene datos de este torrent: Rookparcel escribió en él, o las piezas que contiene superaron su comprobación (o Rookparcel lo creó con [Preasignar espacio para todos los archivos](#preasignar-los-archivos)). Un archivo parcial con ese nombre que el torrent nunca tocó (de otro programa, o recogido pero aún sin comprobar) se conserva, y el Registro lo nombra.

### Preasignar los archivos

*Nuevo en 1.2.141.* Con **Opciones > Preferencias > General > Preasignar espacio para todos los archivos** marcada (en **Al descargar**, desactivada de forma predeterminada), Rookparcel crea cada archivo con su tamaño completo, con su espacio en disco reservado, antes de que se descargue nada de él: los archivos deseados de un torrent cuando este se inicia, y al instante un archivo que usted pasa de **No descargar** a otra prioridad.

- **Lo que aporta:** una descarga que no cabe se detiene al empezar, con un error que nombra el archivo y «No space left on device», y no cerca del final, y el sistema de archivos puede mantener cada archivo en pocos fragmentos. Un disco duro lee un archivo así más deprisa; un SSD no gana nada con eso. En un disco de prueba, un archivo de 4 GB descargado pieza a pieza en orden aleatorio quedó en 56 a 123 fragmentos sin la casilla y en 3 con ella. Leídos desde un disco duro USB, archivos de 2 GB escritos así tardaron 26 s en unos 2000 fragmentos frente a 13 s con la casilla en XFS, y 14,7 s frente a 13,5 s en ext4, que ya los mantiene por sí mismo en menos fragmentos.
- **Lo que cuesta:** no se escribe nada para reservar el espacio, así que iniciar un torrent no tarda más. El espacio libre que muestra el sistema baja de golpe en el tamaño completo del torrent.
- **Se dejan como están:** los archivos que ya están en el disco (descargados en parte, o traídos de otro programa) y los archivos puestos en **No descargar**. Los archivos vacíos y los archivos de relleno no ocupan espacio. Un archivo que usted pone en **No descargar** después de crearlo conserva su tamaño completo.
- **Con Añadir .!ut a los archivos incompletos** marcada, los archivos se crean con sus nombres `.!ut`. Un archivo que estaba completo y ya no está (movido por Sonarr, por ejemplo) se crea en cambio a medida que se descarga, así que no aparece ningún archivo vacío de tamaño completo con su nombre real.
- **Un enlace magnet que espera su cuadro Añadir torrent** (mostrado al llegar sus metadatos) no reserva nada hasta que se responde el cuadro, porque este puede cambiar la carpeta; sus archivos se reservan cuando llegan sus primeros datos.
- **Linux y macOS:** la propia llamada del sistema de archivos reserva el espacio (`fallocate` en Linux, `F_PREALLOCATE` en macOS). Algunos sistemas de archivos no tienen tal llamada, y otros la aceptan pero llenan los archivos de ceros de todos modos: las unidades NTFS, FAT y exFAT (una memoria USB, un disco compartido con Windows) y los recursos compartidos SMB, y en macOS todo salvo APFS y Mac OS Plus (medido en Linux: una escritura cerca del final de un archivo reservado de 3 GB en una unidad NTFS tardó 8,6 s, mientras NTFS llenaba la parte anterior). Rookparcel no reserva nada allí: el **Registro** dice una vez por comprobación que el sistema de archivos de la carpeta de destino no puede reservar espacio sin escribir en los archivos, y los archivos se crean a medida que se descargan, como con la casilla desmarcada. En los sistemas de archivos de copia en escritura (Btrfs, ZFS, APFS), hasta qué punto la reserva mantiene un archivo en pocos fragmentos depende del sistema de archivos.
- **Windows: no disponible**, y la casilla está en gris. Windows no da a un programa normal ninguna llamada que reserve espacio sin escribirlo: Rookparcel solo podría escribir antes cada archivo lleno de ceros, lo que escribe todo dos veces y hace esperar a cada torrent antes de descargar (medido: unos treinta segundos por cada 4 GB en un disco duro USB). En su lugar, Rookparcel marca sus archivos como dispersos, de modo que escribir cerca del final de un archivo nunca hace que NTFS rellene de ceros la parte anterior.
- **FreeBSD: tampoco disponible**, y la casilla está en gris: su llamada rellena el archivo de ceros en los discos UFS, con el mismo coste que en Windows, y ZFS no tiene ninguna.
- **Una ventana a Rookparcel en otro equipo** (véase [Control remoto](Control-remoto)) muestra la casilla marcada o no según esté ajustada allí y, en Windows, puede activarla en un anfitrión Linux o macOS.
- **Forzar comprobación** de un torrent cuyos archivos están preasignados lee cada archivo entero, ya que todos los archivos están ahí con su tamaño completo, así que tarda lo mismo que comprobar una descarga terminada. Mover un torrent así a otra unidad también copia cada archivo entero.

## Cuando falta una unidad o un recurso compartido

*Nuevo en 1.2.76.* Si un torrent que tenía datos descargados no encuentra ninguno de sus archivos al iniciarse, o su carpeta de destino ha desaparecido (un disco USB desconectado, un recurso compartido de red o un montaje que no está, una letra de unidad que aún no está lista), Rookparcel no vuelve a descargar los datos. El torrent se detiene con un error que empieza por la ruta que falta y dice **files missing (the drive, share or folder is not available)**, y conserva las piezas que tenía. Cada 30 segundos Rookparcel vuelve a mirar y, cuando la carpeta ha vuelto, el torrent se inicia solo y continúa sin comprobar de nuevo los archivos. Lo mismo ocurre cuando la unidad desaparece mientras un torrent está descargando. Cerrar Rookparcel mientras tanto no cambia nada: el siguiente inicio encuentra el torrent de nuevo ausente, o de vuelta. **Iniciar** en un torrent retenido lo intenta de inmediato, y vuelve a quedar retenido si los archivos siguen faltando. Un torrent retenido tiene un error, así que el [Apagado automático](Apagado-automático) no lo espera.

Si solo faltan algunos archivos de un torrent (borrados a mano o por un antivirus), solo se vuelven a descargar sus piezas. Si borra a mano toda la carpeta de un torrent, el torrent también queda retenido. Para renunciar a los datos antiguos de un torrent retenido y descargarlo de nuevo, o para aceptar lo que hay ahora en el disco, use **Forzar comprobación**: comprueba los archivos que están y descarga el resto.

## Archivos de más de 4 GB en unidades FAT32

*Nuevo en 1.3.14.* Las tarjetas de memoria y las memorias USB suelen venir formateadas en FAT32, que no admite archivos de 4 GB o más. Rookparcel ahora lo comprueba antes de descargar: un torrent con un archivo así, guardado en una unidad FAT32, se detiene con un error que nombra el archivo y dice que es **demasiado grande para esta unidad** (*too large for this drive*). No se crea nada en la unidad. Lo mismo ocurre cuando pasa un archivo así de **No descargar** a descargarse, y un traslado a una unidad FAT32 (a mano o con **Mover las descargas completadas a:**) no mueve nada.

Para descargarlo, elija una carpeta en otra unidad, ponga el archivo grande en **No descargar** o formatee la unidad en exFAT (formatearla la borra), y después pulse **Iniciar**. exFAT y los demás sistemas de archivos habituales no tienen ese límite.

## E/S de disco inteligente

La E/S de disco inteligente mantiene el equipo con buena respuesta mientras Rookparcel lee y escribe. Sus ajustes están en **Opciones > Preferencias > Juegos** (una página justo encima de Avanzado en la lista de páginas).

La casilla **Usar E/S de disco inteligente** de la Guía de configuración activa o desactiva las cuatro partes a la vez. El ajuste por unidad y, desde 1.3.15, las descargas al ritmo del disco están activados desde el principio; la casilla añade las comprobaciones suaves y la ralentización de las subidas mientras un disco está ocupado. *La Guía de configuración es nueva en 1.1.62. Los ajustes existen desde la 1.1.40; desde la 1.2.79 están en la página Juegos, y las comprobaciones suaves están desactivadas al principio.*

### Comprobación

Una comprobación (por ejemplo, tras **Forzar comprobación**) lee cada pieza del disco y la compara con el torrent. En **Comprobación**:

| Ajuste | Significado | Valor predeterminado |
|---|---|---|
| **Comprobar los torrents con suavidad (prioridad baja, ceder el paso a otros programas)** | Comprueba con la prioridad de disco en segundo plano del sistema, deja en paz los archivos en caché de otros programas y hace pausas mientras las lecturas son más lentas de lo normal, para que el equipo siga respondiendo. Las comprobaciones tardan más mientras el disco está ocupado. | Desactivado |
| **Limitar la comprobación a (MB/s):** | Limita la velocidad de lectura de cada comprobación, para un disco que aún se retrasa durante las comprobaciones suaves. Aquí 1 MB son 1.000.000 de bytes. | Desactivado, 100 |
| **Unidades comprobadas a la vez (un torrent por unidad):** | Cuántas unidades se comprueban al mismo tiempo, un torrent por unidad; los torrents de la misma unidad esperan su turno. De 1 a 8. | 4 |

Las comprobaciones de torrents en unidades distintas se ejecutan en paralelo; dos torrents en una misma unidad se comprueban uno después de otro, para que la unidad no salte de uno a otro. El estado muestra **En cola para comprobar** para un torrent que espera su turno y después **Comprobando** con el porcentaje. *El estado en cola es nuevo en 1.2.76; antes, una comprobación en espera mostraba «Checking 0.0 %».* Una comprobación que usted pide con **Forzar comprobación** no espera una plaza libre en la cola de torrents ([Cola y siembra](Cola-y-siembra)).

*Nuevo en 1.2.76.* Un archivo que existe pero no se puede leer (otro programa lo tiene bloqueado o usted no tiene permiso) detiene la comprobación con un error de archivo, en lugar de contar sus piezas como ausentes y descargarlas de nuevo. Un archivo que no está en absoluto solo pierde sus propias piezas.

### Unidades

| Ajuste | Significado | Valor predeterminado |
|---|---|---|
| **Ajustar según el tipo de unidad (SSD, disco duro, red)** | Detecta si cada carpeta de destino está en un SSD, un disco duro, una unidad extraíble o un recurso compartido de red. Un disco duro o una unidad extraíble recibe entonces como máximo dos trabajos de disco a la vez, un servidor de red cuatro, para que no se saturen. | Activado |

El Registro enumera las unidades que encontró al iniciarse, como «Disk I/O: drive D: (HDD, SATA)». Los puentes USB, los controladores RAID y las máquinas virtuales suelen informar de un tipo equivocado.

**Corregir una suposición errónea.** Use `drive_overrides` en **Opciones > Preferencias > Avanzado**: pares `ruta=tipo` separados por comas, con el tipo `ssd`, `hdd`, `network` o `removable`, por ejemplo `D:/=hdd, E:/=removable`. Gana la ruta que coincide más larga.

1. Abra **Avanzado** y escriba `drive_overrides` en **Filtro:**.
2. Seleccione la fila, escriba los pares en **Valor:** y haga clic en **Establecer**.
3. Haga clic en **Aceptar** o en **Aplicar**.

![Preferencias, página Avanzado](images/prefs-advanced.png)

### Cuando el disco está ocupado

En **Cuando el disco está ocupado**:

| Ajuste | Significado |
|---|---|
| **Ralentizar las bajadas (escrituras en disco)** | *Activado de forma predeterminada desde 1.3.15, y funciona de otra manera.* Las descargas siguen lo que cada unidad escribe de verdad. Rookparcel entrega los datos a la unidad en lotes de alrededor de un segundo de escritura y espera a cada uno, en lugar de dejar que se acumulen gigabytes en memoria. Mientras una unidad se queda atrás (una tarjeta de memoria, una memoria USB, un disco duro ocupado), la descarga se limita un poco por debajo de la velocidad que la unidad admite. Una unidad que da abasto nunca se limita. Antes de 1.3.15 (desactivado de forma predeterminada) se guiaba por lo que tardaba cada escritura, algo que una tarjeta de memoria no muestra hasta que se detiene durante minutos. |
| **Descargar en orden mientras el disco esté demasiado lento** | *Nuevo en 1.3.16*, desactivado de forma predeterminada, bajo la casilla anterior. Mientras una unidad no da abasto y las descargas se ralentizan por ella, los torrents guardados allí descargan sus piezas casi en orden: primero los 128 MB siguientes de cada torrent, los más raros de ellos primero, y después el resto en orden. Una tarjeta de memoria o una memoria USB escribe entonces mucho más deprisa (medido en una tarjeta SD: 1 GB en 52-59 s con una línea de 40 MB/s, frente a 70 s solo con la ralentización y 96 s antes de 1.3.15) y un disco duro busca menos. El enjambre recibe sus piezas raras un poco más tarde, solo mientras el disco es el límite. Un torrent con **Descargar en orden secuencial** conserva ese orden. |
| **Ralentizar las subidas (lecturas de disco)** | Desactivado de forma predeterminada. Mientras una unidad responde a las lecturas claramente más despacio de lo normal, reduce a la mitad la velocidad de subida paso a paso, nunca por debajo de 50 kB/s, y la deja crecer de nuevo cuando el disco está tranquilo. La siembra sube entonces menos, lo que importa en los trackers que cuentan su proporción. |

Nunca aumentan sus propios límites. La ralentización es un solo tope por sentido, compartido con [Mantener el ping bajo](Mantener-el-ping-bajo): gana el tope más bajo. Mientras frena un sentido, la barra de estado lo muestra como «(auto ...)», y el Registro tiene una línea para ello.

## Caché de disco y archivos

**Opciones > Preferencias > Avanzado > Caché de disco** tiene la caché de lectura y la cola de disco. La mayoría de las personas nunca necesita cambiarlas.

En **Caché de lectura del disco**:

| Ajuste | Significado | Valor predeterminado |
|---|---|---|
| **Activar la caché de lecturas del disco** | Guarda en memoria las piezas leídas recientemente, leyendo un bloque que piden los pares junto con sus vecinos, lo que ahorra búsquedas de disco al sembrar. | Activado |
| **Reemplazar el tamaño automático de la caché (MB):** | Usa el tamaño indicado al lado en lugar de los 32 MB automáticos. Una caché mayor puede ayudar en una siembra intensa, a costa de memoria. | Desactivado |
| **Quitar los bloques sin usar durante más de (segundos):** | Descarta los bloques en caché que ningún par ha pedido en ese tiempo. Desactivado, permanecen hasta que bloques más nuevos los desplazan. | Activado, 300 |

**Caché de escritura** (desde 1.2.131). Las descargas tienen su propia caché de escritura: los bloques de una pieza se quedan en memoria hasta que la pieza está completa y luego se escriben juntos. Así un archivo descargado despacio no queda repartido por el disco duro y después se lee más rápido: en un disco duro USB a 5 MB/s, el archivo tuvo un tercio menos de fragmentos y se leyó un 10 % más rápido. A toda velocidad no hay diferencia medible, y en un SSD no aporta nada pero solo cuesta la memoria. En cualquier caso, Rookparcel escribe a través de la caché del sistema.

Desde la 1.2.137 la página Caché de disco tiene una casilla para ella, **Activar la caché de escrituras del disco** (lo mismo que `use_write_cache` más abajo). Su tamaño solo se ajusta en la tabla de **Avanzado** (escriba `write_cache` en **Filtro:**):

| Ajuste | Significado | Predeterminado |
|---|---|---|
| `use_write_cache` | Activa o desactiva la caché de escritura. | true |
| `write_cache_size` | Su tamaño en bloques de 16 KiB, compartido por todos los hilos de disco. -1 es automático, 4096 bloques (64 MB); 0 la desactiva; 16384 son 256 MB; como máximo 262144 (4 GB). | -1 |

- **Cuando se llena**, se escriben primero las piezas que más ocupan, aunque no estén completas: esas piezas se escriben entonces como sin la caché, así que una caché demasiado pequeña para una descarga no cuesta nada, solo ayuda menos.
- **Auméntela** si descarga a un disco duro, suele tener torrents con piezas grandes (8 o 16 MB) y muchos pares, y le sobra memoria: 30 pares que llenan cada uno una pieza distinta de 16 MB necesitan unos 480 MB para mantener enteras todas las piezas. Nadie ha medido aún cuánto mejora.
- **Redúzcala o desactívela** en un equipo con poca memoria, como un NAS pequeño o una VM de 1 GB.
- Los bloques de una pieza que deja de recibir datos se escriben a los dos minutos. Detener, mover o renombrar un torrent y cerrar Rookparcel escriben antes todo.
- **Si Rookparcel se cierra a la fuerza o falla**, se pierde lo que había en la caché (como mucho su tamaño). No se daña nada: una pieza solo cuenta como descargada cuando está escrita, y los bloques perdidos fallan la comprobación al siguiente inicio y se descargan de nuevo.

En **Cola de disco y archivos**:

| Ajuste | Significado | Valor predeterminado |
|---|---|---|
| **Cola de escritura en disco (kB):** | Cuántos datos descargados pueden esperar a escribirse en el disco; por encima de ese valor, Rookparcel deja de leer de los pares hasta que el disco se pone al día. Los valores por debajo de 4 MB actúan como 4 MB. | 1024 |
| **Número máximo de archivos abiertos:** | La mayor cantidad de archivos abiertos a la vez; los demás se cierran y se vuelven a abrir cuando hace falta. Auméntelo cuando muchos torrents o archivos están activos a la vez. | 40 |
| **Hilos de E/S de disco (desde el próximo inicio):** | Los hilos que leen y escriben los datos de los torrents. | 10 |
| **Hilos de hash (no se usa):** | Se conserva por compatibilidad; esta versión no lo usa. Las comprobaciones se ejecutan una por unidad, como se define en la página Juegos. | |

A menos que **Preasignar espacio para todos los archivos** esté marcada ([arriba](#preasignar-los-archivos)), un archivo se crea cuando llegan los primeros datos para él y, en Windows, se marca como disperso, de modo que escribir cerca de su final no hace que NTFS rellene de ceros la parte anterior.

## En la ventana GTK y en la interfaz web

- **Ventana GTK** (Linux, BSD), **macOS** y la **interfaz web**: **Añadir .!ut a los archivos incompletos** y **Preasignar espacio para todos los archivos** también están en la página General, en **Al descargar**. La casilla aparece en gris en FreeBSD, y en la interfaz web cuando Rookparcel se ejecuta en Windows o FreeBSD.
- **Aplicación de macOS**: las mismas páginas y ajustes; las Preferencias se aplican de inmediato, sin **Aceptar** ([Referencia de preferencias](Referencia-de-preferencias#diferencias-en-macos)).
- **Ventana GTK** (Linux, BSD): las mismas páginas Carpetas, Caché de disco y Juegos. Los tipos de unidad también se detectan en Linux, macOS y FreeBSD, cada uno con los métodos propios del sistema.
- **Interfaz web**: las mismas páginas en **Preferencias**, con **Caché de disco** dentro de **Avanzado** y los ajustes de disco en **Juegos**. Las carpetas allí son carpetas del equipo donde se ejecuta Rookparcel, no del navegador.
- **rookparcel-nox**: `--save DIR` define la carpeta de descargas y `--move-on-complete DIR` mueve los torrents terminados; los demás ajustes están en las Preferencias de la interfaz web.

## Páginas relacionadas

- [Cola y siembra](Cola-y-siembra)
- [Dónde guarda Rookparcel sus archivos](Dónde-guarda-Rookparcel-sus-archivos) (ajustes y estado de los torrents, no las descargas)
- [Gestionar torrents](Gestionar-torrents)
- [Referencia de preferencias](Referencia-de-preferencias)
