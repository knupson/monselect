# ¿Se puede mover una ventana ya maximizada a otro monitor con un solo `SetWindowPlacement`?

**Fecha:** 2026-09-10
**Método:** experimento sobre una ventana real (Claude Desktop, `Chrome_WidgetWin_1`), maximizada en `\\.\DISPLAY1`, con `rcNormalPosition` apuntando a `\\.\DISPLAY3`.

## Qué pasó

La regla `claude` (`state: maximized`, monitor de destino `\\.\DISPLAY3`) agotaba los cuatro reintentos y quedaba como resistida, con la ventana sin moverse un píxel:

```
Resisted | att=4 | claude | \\.\DISPLAY3 Maximized; último rect observado (-8,-8)-(1928,1056)
```

`(-8,-8)-(1928,1056)` es `DISPLAY1` maximizada — el borde invisible de DWM explica los 8 px. El log culpaba a la aplicación, pero la aplicación no tenía nada que ver.

## Medición

```
destino: \\.\DISPLAY3 (0,-1080)-(1920,0) 1920x1080
antes  : (-8,-8)-(1928,1056)      DISPLAY1, maximizada

A) SetWindowPlacement(SW_MAXIMIZE, rcNormalPosition dentro de DISPLAY3)
tras A : (-8,-8)-(1928,1056)      idéntico: no se movió

B) SetWindowPlacement(SW_NORMAL, mismo rect) y después SW_MAXIMIZE
   restaurada en (100,-980)-(900,-380)   ya en DISPLAY3
tras B : (-8,-1088)-(1928,-24)    DISPLAY3, maximizada
```

## Conclusiones

1. **Una ventana que ya está maximizada ignora el `rcNormalPosition` nuevo.** `SetWindowPlacement` con `showCmd = SW_MAXIMIZE` sobre una ventana maximizada conserva el estado actual: guarda el rect de restauración, pero no re-maximiza en el monitor que ese rect indica. No hay error ni valor de retorno que lo delate.

2. **Restaurar y volver a maximizar sí funciona**, y no contradice el motivo por el que la spec (§7) pide una sola llamada: la restauración va al rect del destino, así que el fotograma intermedio ya está en el monitor de destino y la ventana no salta desde el viejo.

3. **El paso extra sólo hace falta cuando hay que cruzar de monitor.** Una ventana ya maximizada donde corresponde se deja quieta: reaplicar reglas es rutina — pasa en cada recarga de la config — y restaurar-y-maximizar de gusto costaría un parpadeo visible cada vez.

4. **Un `Resisted` no siempre es una app rebelde.** Acá era una llamada que no podía funcionar, y el mensaje apuntaba en la dirección equivocada. Cualquier estado que se aplique con `SW_MAXIMIZE` — `maximized` y `borderless` — arrastraba el mismo defecto.

## Qué se cambió

`WindowPlacer.Apply` restaura antes de maximizar cuando la ventana está maximizada y su centro no cae en el monitor de destino (`StyleMath.IsMaximized` + `TargetPlacement.ExpectedBounds`).

Verificado en vivo: la misma regla que reportaba `Resisted att=4` pasó a `Applied att=1`, con la ventana en `(-8,-1088)-(1928,-24)`.
