# ¿Qué parte del `monitorDevicePath` sobrevive a un cambio de driver de video?

**Fecha:** 2026-09-10
**Método:** comparación del `rules.yaml` escrito el 2026-09-02 contra `QueryDisplayConfig` + `Get-PnpDevice -Class Monitor` en el mismo equipo, después de que el dueño cambiara el driver de video.

## Qué pasó

Las reglas dejaron de aplicarse por completo. El log del día tenía siete entradas y las siete eran `Skipped`, todas con el mismo detalle:

```
Skipped | WhatsApp | att=0 | el monitor 'display3' no está conectado y la política es Skip
Skipped | RustDesk sesion remota | att=0 | el monitor 'display4' no está conectado y la política es Skip
```

Los cuatro monitores estaban enchufados y encendidos, y `Get-PnpDevice` los reportaba `OK`.

## Medición

`rules.yaml`, escrito el 2026-09-02:

```
\\?\DISPLAY#RDG3150#7&25cebdba&0&UID256#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}
\\?\DISPLAY#GSM57EE#7&25cebdba&0&UID264#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}
\\?\DISPLAY#OOO2223#7&25cebdba&0&UID260#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}
\\?\DISPLAY#BNQ7820#7&25cebdba&0&UID268#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}
```

`QueryDisplayConfig` el 2026-09-10:

```
\\.\DISPLAY1  PRIMARY  (0,0)-(1920,1080)       RDG3150#7&14843091&0&UID256
\\.\DISPLAY2           (1920,-846)-(3000,1074) OOO2223#7&14843091&0&UID260
\\.\DISPLAY3           (0,-1080)-(1920,0)      GSM57EE#7&14843091&0&UID264
\\.\DISPLAY4           (3000,0)-(4920,1080)    BNQ7820#7&14843091&0&UID268
```

## Conclusiones

1. **El tramo del medio no es estable.** `7&25cebdba&0` → `7&14843091&0` en los cuatro paneles a la vez. Es la device-instance del enumerador del adaptador: cambia con la GPU, con el driver, y en principio con una re-enumeración de puertos. Los cuatro cambiaron al mismo valor, o sea que identifica al adaptador, no al panel.

2. **El id de panel del EDID y el `UID` sí sobrevivieron.** `RDG3150`/`UID256`, `GSM57EE`/`UID264`, `OOO2223`/`UID260`, `BNQ7820`/`UID268` quedaron intactos. Esa es la clave estable: panel + UID. El `UID` es lo que distingue dos monitores del mismo modelo en puertos distintos, así que el id de panel solo no alcanza.

3. **El índice `\\.\DISPLAYn` se reasignó**, como ya decía la spec: `GSM57EE` pasó de `DISPLAY2` a `DISPLAY3` y `OOO2223` al revés. Los `label` que MonSelect genera con el número de DISPLAY quedan viejos después de esto; no afectan la colocación, que va por panel, pero sí lo que lee el usuario en la GUI.

4. **Comparar el path entero por igualdad era un punto único de falla silencioso.** El síntoma que ve el usuario ("el monitor no está conectado") describe correctamente lo que el código creía y no tiene nada que ver con la realidad física, que es el peor tipo de mensaje de error.

## Qué se cambió

- `MonitorPath.StableKeyOf` extrae panel + `UID` del path.
- `MonitorRegistry.ResolveDetailed` resuelve en tres escalones: path exacto, clave estable (sólo si es inequívoca entre los monitores conectados), política `if_missing`.
- `MonitorPathHealer` reescribe los paths viejos de `rules.yaml` en el próximo reload, y `RuleEngine` deja en el log cuándo una colocación entró por el escalón tolerante.
