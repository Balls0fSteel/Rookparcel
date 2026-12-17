*Esta página es una traducción de [Transfer cap](Transfer-cap). La página en inglés es la versión de referencia.*

# Límite de transferencia

Esta página trata del límite de transferencia de Rookparcel: un tope de los datos que Rookparcel puede enviar y recibir durante un período, tras el cual detiene todas las transferencias. Está pensado para planes de datos móviles y otras conexiones que cobran o limitan por volumen. Funciona como el Transfer Cap de µTorrent 2.2.1.

*Nuevo en 1.3.47 (la página y el límite), 1.3.48 (detección de conexiones de uso medido en Windows, GTK y `rookparcel-nox`) y 1.3.49 (los gráficos de la pestaña Velocidad). Todavía no está en ninguna versión publicada.*

## Qué hace

Usted elige una cantidad, por ejemplo 30 GB, y un período: los últimos días o cada mes a partir de un día que usted elige (el día de facturación de su plan). Rookparcel cuenta el tráfico de ese período. Al 90 % del límite puede avisarle. Al alcanzar el límite detiene todas las transferencias: los torrents se paran, el DHT se detiene y se rechazan las conexiones entrantes. Las transferencias se reanudan solas cuando el período baja del límite (por ejemplo cuando sale el día más antiguo o empieza el mes nuevo), cuando usted sube el límite o lo desactiva, o cuando elige **Reanudar de todos modos**.

El límite está desactivado hasta que lo active.

## Configurarlo

1. Abra **Opciones > Preferencias > Límite de transferencia**.
2. Marque **Activar el límite de transferencia**.
3. En **Tipo de límite:** elija qué tráfico cuenta: **Subidas**, **Descargas** o **Subidas + descargas**.
4. Escriba la cantidad en **Límite de ancho de banda:** y elija **MB** o **GB** a su lado. La cantidad predeterminada es 30 GB.
5. En **Período:** elija **Los últimos días** (y ajuste **Días:**) o **Cada mes** (y ajuste **Empieza el día:**).
6. En **Contar el tráfico:** elija cuándo cuenta el tráfico. Deje **Siempre** salvo que quiera el límite solo en una conexión de uso medido ([véase abajo](#en-conexiones-de-uso-medido)).
7. Deje marcada **Avisarme al 90 % del límite** si quiere un aviso antes de alcanzar el límite.
8. Haga clic en **Aceptar**.

Si la cantidad es cero, **Aceptar** se rechaza con «El límite de transferencia debe ser mayor que cero». Si en **Contar el tráfico:** eligió un adaptador que ya no está en la lista, se le pide: «Elija el adaptador de red cuyo tráfico cuenta para el límite».

## Los ajustes

| Ajuste | Qué hace |
|---|---|
| **Activar el límite de transferencia** | Detiene todas las transferencias cuando el tráfico del período alcanza el límite, hasta que el período baje de él, se suba el límite o se elija **Reanudar de todos modos**. El DHT también se detiene. |
| **Tipo de límite:** | Qué tráfico cuenta para el límite: **Subidas** (lo que Rookparcel envía), **Descargas** (lo que recibe) o **Subidas + descargas**. |
| **Límite de ancho de banda:** | El límite, con **MB** o **GB** a su lado. Son unidades binarias, como en todo Rookparcel: 1 GB son 1024 MB. |
| **Período:** | **Los últimos días**: hoy y los días anteriores, de modo que cada día sale el día más antiguo. **Cada mes**: desde la medianoche del día indicado debajo, como la factura de un plan móvil. |
| **Días:** | Para **Los últimos días**: cuántos días, hoy incluido, abarca el límite (de 1 a 31). |
| **Empieza el día:** | Para **Cada mes**: el día del mes en que el período vuelve a empezar a medianoche, hora local (de 1 a 31). El día 29, 30 o 31 significa el último día de un mes más corto. |
| **Contar el tráfico:** | Cuándo cuenta el tráfico: **Siempre**, **En conexiones de uso medido** o **Mientras *adaptador* esté conectado**, con una entrada por cada adaptador de red. El tráfico que no cuenta sigue apareciendo en el historial. |
| **Avisarme al 90 % del límite** | Muestra un aviso cuando el período llega al 90 % del límite; otra vez solo después de bajar del 80 %. |
| **Historial de uso del período seleccionado** | El tráfico contado en el período actual y un gráfico ([véase abajo](#el-historial-de-uso)), con **Restablecer historial** y **Reanudar de todos modos**. |

Las fechas de la página usan los días y la zona horaria de su equipo.

## Qué se cuenta

Rookparcel cuenta todo su tráfico en la red, cabeceras incluidas: datos hacia y desde los pares, el DHT, los trackers y las semillas web. El contador de su proveedor aún puede diferir un poco. No se cuentan los canales RSS, las búsquedas ni las comprobaciones de actualizaciones.

## El aviso y la detención

- **Al 90 %**, con **Avisarme al 90 % del límite** activado, recibe un aviso: «Límite de transferencia: 90.2 % usado (…)», con sus propias cifras. Vuelve a llegar solo después de que el uso haya bajado del 80 %.
- **Al llegar al límite**, recibe «Se alcanzó el límite de transferencia (…): se detuvieron todas las transferencias» y la barra de estado muestra **Detenido por el límite de transferencia**. Haga clic en ella para abrir la página Límite de transferencia (su descripción dice «Haga clic para abrir los ajustes del límite de transferencia»).
- **Cuando las transferencias se reanudan**, el Registro dice «Límite de transferencia: las transferencias se reanudan».

Los avisos aparecen como notificación del sistema (en Windows, un globo de la bandeja; véase [Bandeja, notificaciones e inicio](Bandeja-notificaciones-e-inicio)) cuando **Mostrar notificaciones en la bandeja** está activado, y todos se escriben también en el Registro.

**Reanudar de todos modos** (un botón de la página Límite de transferencia) deja que las transferencias sigan por encima del límite hasta que el período baje de él o cambien los ajustes del límite. Se mantiene tras reiniciar. Mientras está en vigor, la barra de estado muestra **Por encima del límite de transferencia**.

**Restablecer historial** olvida el tráfico de todos los días, de modo que el período vuelve a empezar desde cero. Pregunta «¿Restablecer el historial de uso del límite de transferencia? No se puede deshacer.» y no se puede deshacer.

## En conexiones de uso medido

Una conexión de uso medido es aquella en la que se paga por volumen o se tiene una cuota limitada, como un plan móvil o el punto de acceso de un teléfono. Con **Contar el tráfico:** en **En conexiones de uso medido**, solo cuenta el tráfico enviado mientras el sistema indica que la conexión es de uso medido, o no puede saberlo, y solo entonces el límite detiene las transferencias.

Cómo lo sabe el sistema:

| Sistema | Cuenta como de uso medido |
|---|---|
| Windows | El costo de la red es fijo o variable: **Conexión de uso medido** en los ajustes de red de Windows, o un enlace móvil. Rookparcel pregunta aproximadamente una vez por minuto. |
| macOS | La conexión es *cara* (un enlace móvil o el punto de acceso de un teléfono) o *restringida* (modo de datos reducidos en la interfaz). |
| Linux | Con la ventana GTK: el ajuste de uso medido de NetworkManager, a través de GIO. Con `rookparcel-nox`: el ajuste de uso medido de NetworkManager, leído con `busctl` aproximadamente una vez por minuto, si `busctl` y NetworkManager están presentes. |
| FreeBSD, contenedores, cualquier otro sitio | Desconocido. |

Cuando el sistema no lo sabe, la página dice «Este sistema no puede saber si la conexión es de uso medido, así que se cuenta todo el tráfico» y el límite se aplica. Cuando la conexión no es de uso medido, dice «El límite no se aplica ahora: el tráfico no cuenta para él».

### Elegir un adaptador en su lugar

**Mientras *adaptador* esté conectado** cuenta el tráfico solo mientras ese adaptador de red esté conectado, por ejemplo la conexión compartida de su teléfono. Funciona en todos los sistemas.

## El historial de uso

Bajo **Historial de uso del período seleccionado** la página muestra:

- cuánto se ha usado, como «1.2 GB de 30.0 GB usados (4.0 %)», o «El límite de transferencia está desactivado.»;
- **Subido:** y **Descargado:** del período, «Desde el *fecha*» y, con **Cada mes**, «Vuelve a empezar el *fecha*»;
- un gráfico con una barra por día. Las descargas se dibujan bajo las subidas con los colores del gráfico de velocidad, los días del período actual están sombreados, el total acumulado es una línea del color de acento y el límite es una línea del color del texto.

Si no se puede leer el archivo del historial, la página dice «No se pudo leer el historial de uso y se empezó de nuevo.»; si no se puede escribir, «No se puede guardar el historial de uso.»

## Estadísticas y la pestaña Velocidad

**Ayuda > Estadísticas** tiene dos grupos para el límite:

- **Hoy**: **Subido:** y **Descargado:** desde la medianoche local.
- **Límite de transferencia**: **Usado:** (la misma línea de arriba, o «El límite de transferencia está desactivado.») y **Período desde:**.

La pestaña **Velocidad** del panel de detalles tiene una lista desplegable para su gráfico (como en µTorrent 2.2.1):

- **Subidas + descargas**: las velocidades de los últimos diez minutos, como antes.
- **Límite de transferencia**: el período hasta ahora frente al límite. Con el límite desactivado, la pestaña lo indica.
- **Historial de transferencia**: cada byte contado, una barra por día durante 60 días, sin línea de límite, cuente o no el tráfico para el límite.

La elección dura hasta que cierre Rookparcel. Véase [Detalles y archivos del torrent](Detalles-y-archivos-del-torrent#velocidad).

## Dónde se guarda el historial

El historial es el archivo `usage.dat`, en la misma carpeta que la lista de torrents (la carpeta `state` en Windows y macOS). Contiene el tráfico de cada día de los últimos 400 días. Véase [Dónde guarda Rookparcel sus archivos](Dónde-guarda-Rookparcel-sus-archivos).

Para empezar de nuevo, use **Restablecer historial**. Si mueve la carpeta, el historial se mueve con ella.

## Diferencias por plataforma

- **Windows:** la página, el clic en la barra de estado y los globos de la bandeja son como se describe arriba.
- **GTK (Linux, BSD):** la misma página y barra de estado; los avisos son notificaciones del escritorio.
- **macOS:** la misma página y barra de estado; los avisos son notificaciones de usuario. La comprobación de uso medido usa las marcas *cara* y *restringida* del sistema.
- **Interfaz web:** las Preferencias de la interfaz web también tienen la página Límite de transferencia, con el gráfico y los botones. Un aviso aparece como un banner que puede cerrar, y **Detenido por el límite de transferencia** en la barra de estado abre la página. La interfaz web de una ventana de escritorio o de `rookparcel-nox` muestra el límite del programa en el que se ejecuta.
- **Ventanas remotas:** una ventana conectada a otro Rookparcel ([Control remoto](Control-remoto)) sigue el límite y el historial de su servidor, no los de su propio equipo.
- **`rookparcel-nox`:** sin ventana, imprime el aviso y la detención en su consola. Defina el límite en las Preferencias de la interfaz web; véase [Ejecutar rookparcel-nox](Ejecutar-rookparcel-nox).

## Páginas relacionadas

- [Límites de velocidad y programador](Límites-de-velocidad-y-programador)
- [Cola y siembra](Cola-y-siembra)
- [Referencia de preferencias](Referencia-de-preferencias#límite-de-transferencia)
- [Interfaz web](Interfaz-web)
