# Hallazgo 2026-09-12 — MonSelect reubica ventanas auxiliares (menús, popups, frames internos)

> **Estado: RESUELTO y VERIFICADO el 2026-09-12** — los dos síntomas confirmados contra el
> escritorio real, no sólo la causa. El diagnóstico de la sesión que escribió este documento era
> correcto en lo esencial: las reglas le pegaban a ventanas auxiliares, y `state: maximized` llegaba
> a mostrar ventanas que su aplicación nunca quiso mostrar. La causa era más profunda de lo que acá
> se supuso, y una de las correcciones propuestas no alcanzaba. El veredicto está al final, en
> **Resolución**. El cuerpo del documento se conserva como quedó escrito, con las partes que la
> medición desmintió marcadas.

Investigado desde otra sesión de Claude Code, depurando dos síntomas en el equipo del usuario que
resultaron ser el mismo problema de MonSelect. **No se tocó nada de este repo ni de `rules.yaml`.**
Queda acá para que lo valide el agente de este proyecto.

## Síntomas reportados por el usuario

1. **App de escritorio de Claude**: click derecho en su icono de bandeja → el menú contextual se dibuja
   estirado a lo ancho, arriba a la izquierda del monitor superior, en vez de junto al cursor.
   Fallaba el 100% de las veces.
2. **JDownloader**: ventanas en blanco encima suyo con el título `PopupMessageWindow`.

## Causa

Las dos reglas involucradas matchean por `exe` + `class` **sin ningún criterio que distinga la ventana
principal de las auxiliares**:

```yaml
  - name: "JDownloader2"
    match:
      exe: "C:/Program Files/JDownloader/JDownloader2.exe"
      class: "SunAwtFrame"
    place: { monitor: display4, state: maximized }

  - name: "claude"
    match:
      exe: '/^C:\\Program Files\\WindowsApps\\Claude_[\d.]+_x64__pzs8sxrjxfjjc\\app\\claude\.exe$/'
      class: "Chrome_WidgetWin_1"
    place: { monitor: display2, state: maximized }
```

El problema es que esas clases **no son exclusivas de la ventana principal**:

- `Chrome_WidgetWin_1` es la clase de **todo** widget top-level de Chromium/Electron. La ventana del
  menú del tray es un `Chrome_WidgetWin_1` más. MonSelect la maximiza en DISPLAY3 → de ahí el menú
  gigante en el monitor de arriba.
- `SunAwtFrame` es la clase de **todo** `java.awt.Frame`. Java 8 crea uno auxiliar al montar el icono
  de bandeja (`sun.awt.windows.WTrayIconPeer`):

  ```java
  Frame popupParent = new Frame("PopupMessageWindow");
  popupParent.addNotify();
  ```

  `addNotify()` realiza la ventana nativa **sin mostrarla nunca**. Aplicarle `state: maximized`
  implica `ShowWindow(SW_MAXIMIZE)`, **que la hace visible**. O sea: MonSelect no sólo la movió,
  la mostró. Esa ventana no debería ser visible jamás.

**Confirmado.** Ese último párrafo es exacto y describe el peor de los tres defectos.

## Evidencia

`%APPDATA%\MonSelect\logs\monselect-2026-09-12.log`, con la app de Claude reiniciándose a las 12:21:

```
12:21:19.6610658	Applied	claude	3		\\.\DISPLAY3 Maximized
12:21:21.4636260	Applied	claude	1		\\.\DISPLAY3 Maximized
12:21:24.4955552	Applied	claude	1		\\.\DISPLAY3 Maximized
```

La columna de título viene **vacía** en las líneas `Applied`.

**Confirmado, y es peor de lo que se midió acá.** Contando el día entero: **76** líneas `Applied` con
título vacío, y **61 de 61** aplicaciones de la regla `claude` cayeron sobre ventanas sin título. La
regla no le pegó ni una sola vez a la ventana principal en todo el día.

Las ventanas que sí se llaman `Claude` aparecen como `NoMatch`. **Eso amerita revisión aparte**:
sugiere que el match corre contra ventanas sin título todavía asignado, o que la principal se evalúa
en un momento en que el `exe`/`class` no resuelve. Es decir, la regla podría estar aplicándose casi
exclusivamente a las auxiliares.

> **La sospecha era buena, la evidencia citada no.** Las 18 líneas `NoMatch` con título `Claude`
> caen todas en un burst de dos minutos (12:11–12:13), durante esta misma investigación, y son casi
> con seguridad de otra aplicación (una pestaña de Chrome, una terminal). No se puede demostrar ni
> descartar porque **el log no escribía el hwnd**: dos líneas de la misma regla eran
> indistinguibles. Eso se arregló.
>
> La causa real de la columna vacía era otra, y está abajo: las reglas se evaluaban en
> `EVENT_OBJECT_CREATE`, antes de que la aplicación escribiera su título.

Conteo de `Applied` en el día:

```
     61 claude
     16 JDownloader2
      1 WhatsApp
      1 RustDesk sesion remota
      1 Discord
```

Las tres reglas que sí llevan `title` (`WhatsApp`, `Discord`, `Google Chat`) aplican una vez y listo.
Las dos sin `title` aplican decenas de veces por día.

### Por qué costó tanto ubicarlo

`retry_ms: [0, 150, 400, 800]` hace que la reubicación ocurra **después** de que la ventana aparece.
Midiendo con un hook `SetWinEventHook(EVENT_OBJECT_SHOW)`, el `GetWindowRect` del menú daba correcto
— `(1551,795) 186x218`, junto al cursor, en el monitor correcto — y la captura de pantalla 400 ms
después lo mostraba ya maximizado en el otro monitor. Las dos observaciones eran ciertas, en momentos
distintos. Perseguí un supuesto bug de composición de Chromium (`Intermediate D3D Window` "derivada")
que en realidad era la superficie de la ventana **ya reubicada por MonSelect**.

> **`Intermediate D3D Window` tiene una explicación aún más directa.** Es una ventana **hija** de
> Chromium, y MonSelect la estaba evaluando contra las reglas de verdad: el hook entregaba eventos de
> ventanas hijas y nada las filtraba. No era una superficie derivada, era un candidato más en la cola
> del motor. Ver el criterio `WS_CHILD` abajo.

## Verificación

El usuario cerró MonSelect a las 12:21:27 (última línea del log). Con MonSelect cerrado, el menú
debería dibujarse bien. Es el A/B más limpio: abrir el menú con MonSelect cerrado y con MonSelect
abierto.

## Sugerencias

**Nivel reglas** (lo que el usuario puede hacer ya, sin tocar código):

- `claude`: agregar `title: "Claude"` para excluir las auxiliares sin título.
- `JDownloader2`: agregar `title: /^JDownloader 2/`. Ojo que un `title: "JDownloader"` por substring
  también matchearía `Actualizador de JDownloader`, que es otra ventana auxiliar.
- `Spotify` tiene el mismo riesgo: matchea `Chrome_WidgetWin_1` sin `title`.

> **No hizo falta: `rules.yaml` quedó sin tocar.** Y el workaround habría funcionado por un motivo
> distinto del supuesto — con las reglas evaluándose en CREATE, el título está vacío y una regla con
> `title:` no puede matchear en ese momento; habría matcheado recién en el evento SHOW posterior. O
> sea, se apoyaba en el bug de al lado.

**Nivel producto** — pedirle al usuario que escriba `title` en cada regla es frágil, porque el título
cambia y porque las ventanas auxiliares suelen tener título vacío, que es justo lo que no se puede
expresar. Vale la pena que MonSelect descarte por sí solo lo que no es una ventana de aplicación
antes de siquiera evaluar reglas.

**Este es el párrafo que acertó, y es el que se implementó.** Los criterios candidatos que proponía,
contrastados contra el escritorio real:

- ~~Ventanas con dueño (`GetWindow(hwnd, GW_OWNER) != NULL`): menús, diálogos y popups lo tienen.~~
  **Necesario pero insuficiente.** Atrapa los menús y popups que sí se muestran, y no atrapa nada de
  lo que causaba las 76 aplicaciones diarias.
- ~~`WS_EX_TOOLWINDOW`, o `WS_POPUP` sin `WS_CAPTION`.~~ **`WS_EX_TOOLWINDOW` sí, en conjunto con el
  dueño. `WS_POPUP` sin `WS_CAPTION` no sirve**: la auxiliar culpable de Claude Desktop tiene
  `WS_CAPTION` y no tiene `WS_POPUP`.
- ~~Ventanas que no aparecen en la barra de tareas / no son "alt-tabbables".~~ Equivale a lo
  anterior, con el mismo agujero.
- **Ventanas que nunca fueron mostradas: acertado, y es el criterio decisivo.** Es el único que
  atrapa a la ventana que provocaba las 76 aplicaciones diarias.

Esa última es la más importante: independientemente de las reglas, `state: maximized` no debería
poder hacer visible una ventana oculta. **Correcto, y ahora es una invariante del `WindowPlacer`.**

Faltaba un quinto criterio que este documento no menciona: **`WS_CHILD`**. Ver abajo.

## Contexto del equipo

Layout de monitores (los 4 a 96 dpi): `DISPLAY1 (0,0)` primario RDG3150 · `DISPLAY2 (1920,-846)`
portrait OOO2223 · `DISPLAY3 (0,-1080)` GSM57EE · `DISPLAY4 (3000,0)` BNQ7820. En `rules.yaml` el
alias `display2` apunta a GSM57EE, o sea el DISPLAY3 físico — no confundir.

Descartado con evidencia durante la investigación, por si aparece ruido: `TrackPopupMenuEx` de USER32
coloca los menús correctamente; los desplegables `<select>` de Chrome caen bien tanto en coordenadas
positivas como negativas; no hay overlays inyectando (Lossless Scaling, RTSS, PowerToys, DisplayFusion,
Windhawk, AutoHotkey: ninguno); sin HDR; DWM en composición normal.

---

# Resolución — 2026-09-12

## La causa raíz que faltaba

`WindowWatcher` instalaba **un solo hook sobre un rango de 32.768 eventos**:

```csharp
SetWinEventHook(EVENT_SYSTEM_FOREGROUND /* 0x0003 */, EVENT_OBJECT_SHOW /* 0x8002 */, ...)
```

`SetWinEventHook` toma `(eventMin, eventMax)` — un **rango**, no una lista de dos. Entre 0x0003 y
0x8002 cae `EVENT_OBJECT_CREATE` (0x8000), y con él todo lo demás. De ahí salen los dos síntomas que
este documento no lograba unir:

- las reglas se evaluaban en **CREATE**, antes de que la aplicación escribiera su título → la columna
  de título vacía en **todas** las líneas `Applied`;
- en CREATE la ventana **todavía no fue mostrada**, y `state: maximized` se aplica con un `showCmd`
  que la **hace** visible → el `Frame("PopupMessageWindow")` de Java en pantalla, y el widget del
  menú de bandeja maximizado.

Corroborado por el volumen del log: 34k–53k líneas por día. Ahora son tres hooks puntuales
(`FOREGROUND`, `SHOW`, `DESTROY`), cada uno con `eventMin == eventMax`.

## El criterio de "ventana de aplicación"

`StyleMath.IsApplicationWindow(visible, hasOwner, style, exStyle)`. Cuatro criterios, y **ninguno
alcanza solo** — medido contra el escritorio del usuario, no deducido:

| criterio | qué atrapa que los otros dejan pasar |
|---|---|
| `visible` | las que su framework creó y nunca mostró. La culpable de Claude Desktop (`Chrome_WidgetWin_1`, sin título, en 560,224 800x600) **no tiene dueño, no es toolwindow, no es popup y sí tiene `WS_CAPTION`** |
| `!WS_CHILD` | `Chrome_RenderWidgetHostHWND` ("Chrome Legacy Window") e `Intermediate D3D Window`: visibles, sin dueño, sin toolwindow |
| dueño · `WS_EX_TOOLWINDOW` | menús, popups y tooltips **mientras están en pantalla**: ahí son visibles de verdad y el primer criterio no los toca |
| `WS_EX_APPWINDOW` | gana sobre dueño y toolwindow (no sobre visible ni `WS_CHILD`), para no comerse una ventana legítima |

## Las tres capas

1. **`WindowWatcher`** — tres hooks puntuales en vez de un rango.
2. **`RuleEngine`** — descarta lo que no es ventana de aplicación antes de evaluar regla alguna, en
   el camino automático y en "probar esta regla". Sin línea de log: aparecen de a decenas por minuto
   y taparían el log justo cuando hay que leerlo.
3. **`WindowPlacer`** — invariante dura, independiente de las reglas: si la ventana no está visible,
   no se la toca. Vive en el único punto por el que pasa toda mutación, así que la garantía no
   depende de que cada camino nuevo se acuerde de filtrar.

## Medición, no confianza

El primer intento —sólo el criterio de visibilidad— **falló**, y lo detectó el log del escritorio,
no los tests:

```
Applied con título vacío (auxiliares maximizadas), 2026-09-12:
  antes del fix              : 76
  sólo filtro de visibilidad :  12   ← insuficiente
  criterio completo          :   0
```

Clasificación en vivo con el criterio completo: **60 descartadas / 12 evaluadas**, y las 12 son
ventanas de aplicación reales con título. End-to-end con `--apply-now`:

```
Applied  WhatsApp  0x10704  [WhatsApp]          \\.\DISPLAY2 Normal
Applied  claude    0xC0B10  [Claude]            \\.\DISPLAY3 Maximized
Applied  Discord   0x107AE  [Amigos - Discord]  \\.\DISPLAY2 Normal
```

`claude` aplicando a la ventana que se llama Claude: antes no pasó ni una vez en todo el día.

## Defectos encontrados de paso

- **El log no escribía el hwnd.** Es lo que impidió resolver la duda de las 18 líneas `NoMatch`.
  Agregado como columna 5; los logs anteriores al 2026-09-12 tienen 6 columnas y el título cae en
  `$5`, no en `$6`.
- **Un título con saltos de línea partía el registro.** Los instaladores de InnoSetup ponen el
  párrafo entero del diálogo como título; escrito crudo, rompía el TSV y corría las columnas de todo
  lo que seguía. Encontrado leyendo la verificación de este mismo arreglo. Sanitizado.
- **`--diagnose` escondía las ventanas sin título** — justo las que el motor estaba tocando. Ahora
  las muestra, con `visible/dueño/exstyle` y el veredicto del motor.
- **`--diagnose` imprimía al vacío.** `MonSelect.App` es `WinExe` y no hereda la consola del padre,
  así que `Console.WriteLine` se perdía salvo redirección a archivo. Se descubrió teniendo que
  escribir una herramienta aparte para ver lo que `--diagnose` ya sabía y no podía mostrar. Resuelto
  con `AttachConsole(ATTACH_PARENT_PROCESS)`.
- **`ForgetProcess` no lo llamaba nadie**, ni en `RuleEngine` ni en `WindowProbe`. Windows recicla
  los pids, y el cache de `pid → exe/cmdline` los daba por buenos: una regla podía matchear la
  aplicación equivocada, o dejar de matchear la correcta, sin error visible. Ahora el cache se valida
  contra el instante de arranque del proceso, y el estado de `apply: first` lleva ese instante en la
  clave. No depende de que nadie avise nada.
- **El conjunto de ventanas ya colocadas no soltaba handles nunca.** Crecía sin techo en un proceso
  que corre todo el día, y un valor de hwnd reciclado dejaba a la ventana nueva marcada como "ya
  colocada" para siempre. Resuelto con el hook de `EVENT_OBJECT_DESTROY`.

## Herramienta nueva

`dotnet run --project tools/probe/Probe.csproj -- --watch-windows 60`

Engancha el mismo hook que la app y vuelca **cada** ventana que aparece, con
`vis/dueño/exstyle/class/title` y el veredicto `EVALUA` o `DESCARTA`. Es el instrumento para el bug
de "la regla le pega a la ventana equivocada": las auxiliares no salen por ningún otro lado.

## Los dos síntomas, confirmados en el escritorio

**Síntoma 2 — JDownloader.** Verificado con la aplicación abierta. Las dos ventanas conviven y la
regla matchea a las dos por `exe` + `class`:

```
0xD001B2  SunAwtFrame  JDownloader 2       Vis=True   -> Applied a DISPLAY4
0x1B0AEA  SunAwtFrame  PopupMessageWindow  Vis=False  -> intacta, 136x39 en 0,0
```

El `PopupMessageWindow` no tiene dueño, no es toolwindow, no es popup y sí tiene `WS_CAPTION`: el
único criterio que lo frena es la visibilidad. Sigue oculto. Antes, `state: maximized` lo ponía a
pantalla completa.

**Síntoma 1 — el menú de bandeja de Claude.** Confirmado por el usuario: el menú se dibuja donde
corresponde. El log del mismo período no tiene una sola línea `Applied` con la columna de título
vacía, que es la firma que dejaban las auxiliares.

Estado del build final, desde las 13:04:54:

```
lineas: 23   mal formadas: 0   Applied: 4   Applied sin titulo: 0

13:04:59  JDownloader2  0xD001B2  [JDownloader 2]
13:05:10  JDownloader2  0xD001B2  [JDownloader 2]
13:05:10  WhatsApp      0x10704   [WhatsApp]
13:05:10  Discord       0x107AE   [Amigos - Discord]
```

Las cuatro son ventanas principales, con título y con hwnd estable.

**Señal de regresión**, si alguna vez vuelve: un `Applied` con la columna de título vacía. Es lo que
dejaban las auxiliares, y ya no debería aparecer nunca.

---

# Secuela — el menú de bandeja de JDownloader, 2026-09-12 a la tarde

El criterio de arriba no alcanzaba. Síntoma nuevo del usuario: **click derecho en el icono de
JDownloader en la barra → el menú se abre a pantalla completa**. Los cuatro criterios lo dejaban
pasar entero, y la firma de la mañana —`Applied` con título vacío— no aparecía: estas líneas traen
título.

## Lo que el log ya decía

```
14:35:42  Applied  JDownloader2  0x6D01A2  [JDownloader]  \\.\DISPLAY4 Maximized
17:10:41  Applied  JDownloader2  0x1508BC  [JDownloader]  \\.\DISPLAY4 Maximized
17:10:43  Applied  JDownloader2  0x1608BC  [JDownloader]  \\.\DISPLAY4 Maximized
19:28:51  Applied  JDownloader2  0x420B72  [JDownloader]  \\.\DISPLAY4 Maximized
```

Cuatro hwnd distintos, todos efímeros —ninguno existe al enumerar el proceso— y ninguno es la
ventana principal, que es `0x3E0BE4` y se llama `JDownloader 2 - ...`. El título a secas
`JDownloader` era la pista, pero por sí solo no dice qué clase de ventana es.

## La medición

`--watch-windows` con el menú abriéndose:

```
19:40:05.613 DESCARTA 0xB1083E vis=NO style=0x860B0000 ex=0x0 SunAwtFrame "JDownloader" 326x417 (1537,626)
19:40:05.617 EVALUA   0xB1083E vis=si style=0x960B0000 ex=0x0 SunAwtFrame "JDownloader" 326x417 (1537,626)
```

Nace oculta y **4 ms** después se muestra, ya en su tamaño y junto al cursor. Ahí el motor la
evaluaba y la regla la maximizaba.

| | style | qué tiene |
|---|---|---|
| menú de bandeja | `0x960B0000` | `WS_POPUP`, **sin** `WS_CAPTION`, sin `WS_THICKFRAME`, sin dueño, exstyle 0 |
| ventana principal | `0x17CF0000` | `WS_CAPTION` + `WS_THICKFRAME`, **sin** `WS_POPUP` |

El menú de JDownloader no es un menú de Windows: es un `java.awt.Frame` que la aplicación dibuja por
su cuenta, de la misma clase `SunAwtFrame` que su ventana principal. Por eso `exe` + `class` no los
distingue, y por eso ninguno de los cuatro criterios servía — es visible de verdad, no tiene dueño,
no es toolwindow y no es hija.

## El quinto criterio

`WS_POPUP` **sin** `WS_CAPTION` → no es ventana de aplicación. Una ventana así no tiene por dónde
agarrarla ni botón de maximizar: no es algo que una persona acomode en un monitor.

**Las dos condiciones juntas, nunca cada una por su lado.** Medido contra las ventanas vivas de este
escritorio:

- exigir `WS_CAPTION` a secas se comería los juegos en borderless — Diablo Immortal es `0x15000000`,
  sin caption y sin `WS_POPUP`;
- descartar todo `WS_POPUP` se comería el marco de las apps de Store — `ApplicationFrameWindow` es
  `0x95CF0000`, popup **con** caption.

Con la conjunción, de todas las ventanas visibles del escritorio sólo caen dos `Windows.UI.Core.CoreWindow`
(el contenido de Configuración y el host de entrada de texto), que el motor evaluaba al pedo. Ninguna
ventana con regla cambia de veredicto.

`WS_EX_APPWINDOW` le gana, igual que a dueño y toolwindow. `visible` y `WS_CHILD` siguen sin ser
negociables.

## El agujero que abría el criterio nuevo, tapado en el mismo movimiento

`state: borderless` le saca `WS_CAPTION` a la ventana. Una ventana principal que además sea
`WS_POPUP` quedaría, después de que la tocamos nosotros, idéntica a un menú de bandeja: MonSelect
dejaría de reconocer como ventana de aplicación **justo a la que está administrando**, sin error a la
vista.

Por eso `WindowProbe` clasifica con el style **original** de las ventanas que figuran en el
`StyleStore` — las que desmarcamos nosotros —, validando pid + instante de arranque como el cache de
exe y command line. La clasificación mira la ventana como la creó su aplicación, no como quedó
después de que la tocamos.

## Verificado en el escritorio

Cinco aperturas del menú con el build nuevo ya vivo:

```
19:56:54  DESCARTA 0x780186  326x417 en (1542,626)
19:56:55  DESCARTA 0x790186  326x417 en (1531,626)
19:57:10  DESCARTA 0x5D0338  326x417 en (1547,626)
19:57:11  DESCARTA 0x5E0338  326x417 en (1538,626)
```

Tamaño propio, junto al cursor. Y la principal sigue administrada en el mismo período:
`EVALUA 0x3E0BE4 → Applied JDownloader2 → DISPLAY4 Maximized`, 19:57:09.

**Un resto que no es nuestro.** La primera apertura después del reinicio (19:56:53) salió maximizada
igual, con `style=0x970B0000` — `WS_MAXIMIZE` ya puesto **antes** de que el motor la viera, y el
motor la descartó. Es JDownloader recordando en su propio `Frame` el estado que le dejó el build
viejo; Java conserva el `extendedState` aunque recree la ventana nativa. Se limpió sola en la
apertura siguiente. Si alguna vez reaparece, la firma es esa: maximizada ya en la línea `DESCARTA`,
sin `Applied` que la acompañe.

## El instrumento

`--watch-windows` ahora imprime el `style` crudo junto al veredicto, y acepta un archivo:

```
dotnet run --project tools/probe/Probe.csproj -- --watch-windows 2700 C:\ruta\watch.txt
```

Las dos cosas por el mismo motivo: sin el `style` no se puede elegir qué criterio distingue una
auxiliar de la principal, que es la única pregunta para la que existe este modo; y las ventanas que
importan son las efímeras, que aparecen cuando la persona usa el escritorio y no cuando uno mira la
consola. Escrito a disco, el instrumento se deja corriendo y la evidencia queda esperando.
