# Paridad de `MonSelect.App` (C#) → `monselect-app` (Rust)

Este documento mapea cada archivo de `src/MonSelect.App/`, cada funcionalidad visible para el usuario y todas las diferencias conocidas respecto de la implementación original en C# (WPF + WinForms).

## 1. Mapa de archivos (`src/MonSelect.App/` → `rust/monselect-app/`)

| Archivo C# (`src/MonSelect.App/`) | Módulo / archivo Rust (`rust/monselect-app/`) | Notas |
| --- | --- | --- |
| `MonSelect.App.csproj` | `Cargo.toml`, `build.rs` | Subsistema `WinExe` (`#![windows_subsystem = "windows"]`), dependencias (`eframe`, `tray-icon`, `notify`, `windows`, `embed-resource`). |
| `app.manifest` | `app.manifest`, `app.rc`, `build.rs` | Manifiesto XML idéntico (`PerMonitorV2`, `longPathAware`, Windows 10/11 `supportedOS`), compilado e incrustado como recurso `RT_MANIFEST` (`1`) con `embed-resource`. |
| `AssemblyInfo.cs` | *(no aplica en Rust)* | Atributo exclusivo de temas de recursos XAML de WPF (`ThemeInfo`). El tema visual se aplica en `src/gui_window.rs::apply_theme`. |
| `Program.cs` | `src/main.rs`, `src/cli.rs` | Punto de entrada, precedencia de flags CLI (`--install-autostart`, `--uninstall-autostart`, `--apply-now`, `--diagnose`, `--gui` y modo bandeja por defecto). |
| `Autostart.cs` | `src/autostart.rs` | Registro y baja de la tarea programada `"MonSelect"` con `schtasks.exe` (`/SC ONLOGON /RL HIGHEST /F`). |
| `ConsoleAttach.cs` | `src/console_attach.rs` | `GetStdHandle(STD_OUTPUT_HANDLE)` y `AttachConsole(ATTACH_PARENT_PROCESS)` cuando stdout no está redirigido. |
| `ConfigPaths.cs` | `src/config_paths.rs` | Rutas bajo `%APPDATA%\MonSelect`: `rules.yaml`, `borderless.json` y `logs/`. |
| `ApplyLogFile.cs` | `src/apply_log_file.rs` | Volcado diario `monselect-yyyy-MM-dd.log` separado por tabs (7 columnas), notas (`Note`) y poda (`prune`) con retención de 7 días. |
| `Bootstrap.cs` | `src/bootstrap.rs` | Grafo de objetos (`BoundedWindowSystem` con presupuesto de 1 s, `StyleStore`, `WindowPlacer`, `MonitorRegistry`, `WindowProbe`, `RuleEngine`, `WindowWatcher`), `ensure_config_exists`, `heal_monitor_paths`, `migrate_rect_space`, `reload_config` con reintento de 50 ms y watcher de `rules.yaml` con debounce de 300 ms vía `notify`. |
| `DiagnoseMode.cs` | `src/diagnose_mode.rs` | Hook de `WindowWatcher` en vivo que imprime `hwnd`, `title`, `exe`, `cmdline`, `class`, `state`, `bounds`, `visible`, `dueno`, `exstyle` (`TOOLWINDOW`/`APPWINDOW`) y veredicto del motor. |
| `TopLevelWindows.cs` | `src/top_level_windows.rs` | `EnumWindows` filtrando `IsWindowVisible(hwnd) && GetWindowTextLengthW(hwnd) > 0`. |
| `TrayIcon.cs` | `src/tray_icon.rs` | Generación por código del icono RGBA 16×16 (marco `#D6DCE4`, cuerpo `#0E1116`, pantalla ámbar `#E8A33D` y pie). |
| `TrayHost.cs` | `src/tray_host.rs` | Icono y menú contextual de bandeja (`tray-icon`), doble click para abrir GUI, tooltip truncado a 63 caracteres y globos de notificación Win32 (`Shell_NotifyIconW`). |
| `Tokens.cs` | `src/tokens.rs` | Paleta de colores (`Ink`, `Panel`, `Line`, `Text`, `Muted`, `Accent`, `Match`, `Alarm`, `AccentFill`, `RowHover`) y nombres de fuentes. |
| `IndexPlusOneConverter.cs` | `src/converters.rs` (`index_plus_one`) | Conversión de índice base 0 a prioridad base 1 para la columna `#`. |
| `TailTruncateConverter.cs` | `src/converters.rs` (`tail_truncate`) | Recorte con elipsis inicial (`…`) conservando los últimos `max - 1` caracteres (por defecto 40). |
| `OpenWindowRow.cs` | `src/open_window_row.rs` (`OpenWindowRow`) | Modelo de fila de la tabla *Ventanas abiertas* y rectángulo del mapa (`visible_bounds`). |
| `OpenWindowRowBuilder.cs` | `src/open_window_row.rs` (`build`, `build_from`, `process_name`) | Construcción y ordenamiento alfabético (insensible a mayúsculas) de las ventanas abiertas con título. |
| `RuleRow.cs` | `src/rule_row.rs` (`RuleRow`) | Modelo de fila de la tabla *Reglas*, resumen de criterios (`exe`, `class`, `cmdline`, `title`, `aumid`), destino (`→`) y conteo de matcheo en vivo (`0 — no matchea ninguna` o `N`). |
| `DesktopMap.cs` | `src/desktop_map.rs` | Mapa a escala de monitores (incluyendo orígenes negativos) y ventanas, chips de identidad de monitor en la esquina superior derecha, supresión de etiquetas superpuestas (>30 %), orden Z por área/selección y click sobre ventanas. |
| `GuiWindow.xaml` + `GuiWindow.xaml.cs` | `src/gui_window.rs` | Ventana principal (`1200×820`, mín. `900×600`), banner de error de `rules.yaml`, pestañas *Ventanas abiertas* y *Reglas*, grillas, barra de captura y acciones por fila (`↑`, `↓`, `Editar`, `Probar`, `Eliminar`, checkbox `ON` y doble click). |
| `CaptureWindowDialog.xaml` + `CaptureWindowDialog.xaml.cs` | `src/capture_window_dialog.rs` | Diálogo de captura guiada (`820×640`, mín. `620×480`) con refresco cada 200 ms, mapa en vivo y estado del monitor/estado/rect visible. |
| `CreateRuleDialog.xaml` + `CreateRuleDialog.xaml.cs` | `src/create_rule_dialog.rs` | Diálogo de creación de regla (`640×620`, no redimensionable) con nombre sugerido, regex estable de título opcional, argumentos de línea de comando opcionales y vista previa YAML en vivo. |
| `RuleEditorDialog.xaml` + `RuleEditorDialog.xaml.cs` | `src/rule_editor_dialog.rs` | Editor completo de regla (`1040×760`, mín. `860×600`) en dos columnas: todos los campos, bleed (automático/nunca/fijo + medición en vivo), ventanas abiertas que matchean ahora, lista de problemas de validación y vista previa YAML. |

---

## 2. Mapa de funcionalidades visibles para el usuario

| Funcionalidad | Ubicación en Rust |
| --- | --- |
| `--install-autostart` / `--uninstall-autostart` | `src/cli.rs`, `src/autostart.rs` (`TASK_NAME = "MonSelect"`, `schtasks.exe /Create /TN MonSelect /TR "\"<exe>\"" /SC ONLOGON /RL HIGHEST /F` y `/Delete /TN MonSelect /F`). |
| `--apply-now` (con consola adjunta y log en disco) | `src/main.rs::apply_now`, `src/console_attach.rs::to_parent_if_needed`, `src/bootstrap.rs::start_for_one_shot`. Imprime `reglas aplicadas a N ventanas`. |
| `--diagnose` (con consola adjunta) | `src/diagnose_mode.rs::run`, `src/console_attach.rs::to_parent_if_needed`. |
| Modo residente en bandeja y `--gui` | `src/main.rs::run_resident`, `src/tray_host.rs`, `src/gui_window.rs`. |
| Curación de paths de monitor (`MonitorPathHealer`) y nota en log | `src/bootstrap.rs::heal_monitor_paths` → `monselect_core::rules::heal` + `ApplyLogFile::write_note`. |
| Migración de rects v1 → v2 (`RectSpaceMigration`) y notas en log | `src/bootstrap.rs::migrate_rect_space` → `monselect_core::rules::migrate` + `ApplyLogFile::write_note`. |
| Recarga automática de `rules.yaml` con debounce de 300 ms | `src/bootstrap.rs::watch_config` y `debounced_reload` (usando `notify`). |
| Persistencia de estilos `borderless.json` y reversión desde bandeja | `src/bootstrap.rs::revert_all_borderless`, `src/tray_host.rs` (`"Revertir bordes quitados (borderless)"`). |
| Menú de bandeja (`Abrir MonSelect`, `Aplicar reglas ahora`, `Abrir rules.yaml`, `Recargar config`, `Revertir bordes quitados (borderless)`, `Salir`) | `src/tray_host.rs`. |
| Pestaña *Ventanas abiertas*: estado, botón `Actualizar`, `DesktopMap`, leyenda de ventana seleccionada, tabla de 8 columnas con tooltips de `EXE` y `COMMAND LINE`, checkboxes de captura y botón `Capturar posición de esta ventana` | `src/gui_window.rs::render_open_windows_tab`, `src/gui_window.rs::render_open_windows_grid`, `src/desktop_map.rs::render`. |
| Pestaña *Reglas*: estado, prioridad, botón `Actualizar`, tabla de 8 columnas (`#`, `ON`, `NOMBRE`, `MATCHEA`, `DESTINO`, `ESTADO`, `VENTANAS ABIERTAS QUE MATCHEAN`, acciones `↑`/`↓`/`Editar`/`Probar`/`Eliminar`) y mensaje cuando no hay reglas | `src/gui_window.rs::render_rules_tab`, `src/gui_window.rs::render_rules_grid`. |
| Flujo de captura guiada + vista previa editable (`CaptureWindowDialog` → `CreateRuleDialog`) | `src/gui_window.rs::start_create_rule_flow`, `src/capture_window_dialog.rs`, `src/create_rule_dialog.rs`. |
| Edición de regla existente con validación y matcheo en vivo (`RuleEditorDialog`) | `src/rule_editor_dialog.rs`. |

---

## 3. Pruebas unitarias en `rust/monselect-app/src/tests.rs`

1. `cli_parses_all_supported_commands_and_precedence`
2. `autostart_builds_exact_schtasks_arguments`
3. `config_paths_resolves_standard_files_under_root`
4. `index_plus_one_and_tail_truncate_match_csharp_converters`
5. `apply_log_formats_entries_notes_and_prunes_old_files`
6. `diagnose_mode_formats_window_dump_and_exstyle_flags`
7. `open_window_row_builder_filters_sorts_and_maps_fields`
8. `rule_row_builds_summary_destination_and_live_match_counts`
9. `desktop_map_scales_monitors_suppresses_overlapping_labels_and_orders_windows`
10. `dialogs_and_gui_helpers_preserve_validation_and_spanish_messages`
11. `tray_tooltip_balloon_and_icon_pixels_match_spec`
12. `bootstrap_seeds_heals_migrates_and_preserves_rules_on_invalid_yaml`
13. `resident_decisions_cover_mutex_csharp_and_gui_modes`
14. `unread_style_store_is_never_saved_after_lock_is_released`
15. `watcher_errors_are_logged_and_notified_and_shutdown_is_idempotent`

Las pruebas de diálogos también verifican que captura, creación y edición bloquean las acciones principales y que intentar abrir otro diálogo conserva la edición pendiente.

---

## 4. Diferencias explícitas y elementos no portados o adaptados

1. **Framework de UI (WPF + WinForms → `eframe`/`egui 0.38` + `tray-icon 0.29`):**
   - No existen archivos XAML ni `AssemblyInfo.cs` en Rust; las vistas, tablas y diálogos se renderizan en modo inmediato con `egui`.
   - Los tres diálogos modales (`CaptureWindowDialog`, `CreateRuleDialog`, `RuleEditorDialog`) se abren mediante `ctx.show_viewport_immediate` con los mismos títulos y dimensiones que las ventanas WPF originales; los cuadros de alerta/confirmación usan `MessageBoxW` nativo de Win32 (el mismo API subyacente que `System.Windows.MessageBox.Show`).
2. **Ciclo de vida de la ventana en modo bandeja:**
   - En modo bandeja puro (sin `--gui`), el hilo principal ejecuta un bucle ligero `GetMessageW` de Win32 sin inicializar `eframe`/`wgpu` hasta que el usuario pide abrir la ventana (*Abrir MonSelect* o doble click en el icono).
   - Una vez inicializada `eframe`, cerrar la ventana con el botón `X` intercepta el cierre (`ViewportCommand::CancelClose`) y oculta la ventana (`SW_HIDE` / `ViewportCommand::Visible(false)`) para mantener el proceso residente en la bandeja, dado que `winit` en Windows sólo admite crear un `EventLoop` por proceso.
3. **Menú de bandeja y globos de notificación:**
   - `tray-icon` / `muda` construye un menú nativo Win32; a diferencia de `ToolStripMenuItem` en WinForms, `muda::MenuItem` no expone estilo de fuente en negrita para el primer ítem (`"Abrir MonSelect"`).
   - `tray-icon 0.29` no expone un método propio para globos (`ShowBalloonTip`); `src/tray_host.rs` los emite directamente mediante `Shell_NotifyIconW(NIM_MODIFY, &NOTIFYICONDATAW)` con `NIF_INFO` sobre la ventana del icono de bandeja del hilo actual.
4. **Resolución de nombre de proceso (`OpenWindowRowBuilder.ProcessName`):**
   - En C# se invoca `Process.GetProcessById(pid).ProcessName` con fallback a `Path.GetFileNameWithoutExtension(info.ExePath)`. En Rust (`src/open_window_row.rs::process_name`) se extrae directamente el stem de `info.exe_path` (o de `monselect_core::win32::exe_path(pid)` si no estaba en `WindowInfo`), evitando abrir handles adicionales a cada proceso en cada refresco de la grilla. Para procesos elevados inaccesibles donde `OpenProcess` falla, devuelve `""` en la tabla (o `"?"` en `RuleEditorDialog`, igual que el fallback de C#).
5. **Ordenamiento de `OpenWindowRowBuilder` y truncado de cadenas:**
   - `OpenWindowRowBuilder` ordena por `title.to_lowercase()` (equivalente Unicode en Rust a `StringComparer.CurrentCultureIgnoreCase` para títulos habituales).
   - `tail_truncate`, `format_tooltip` y `format_config_error_balloon` operan sobre valores escalares Unicode (`chars()`) en lugar de unidades UTF-16 (`string.Length`), evitando cortar codepoints fuera del BMP.
6. **Rasterizado del icono de bandeja (`TrayIcon`):**
   - En C# se dibuja con `System.Drawing.Graphics` (`SmoothingMode.AntiAlias`); en Rust (`src/tray_icon.rs::rgba_16x16`) se genera directamente el buffer RGBA 16×16 píxel a píxel con las mismas coordenadas y colores exactos de `Tokens`.

## 5. Correcciones de la revisión del residente (2026-12-25)

1. **Historial de bordes:** la carga de `borderless.json` reintenta una vez tras 50 ms, como la lectura de reglas. Si persiste el error de E/S, el almacén queda de sólo lectura durante toda la sesión, incluso si el archivo vuelve a estar disponible. Se escribe una nota en el apply log y se encola un globo de bandeja. El JSON corrupto conserva la tolerancia del core. `StyleStore::load` distingue la ausencia del archivo de otros errores de lectura sin usar `Path::exists`, que oculta errores de E/S.
2. **Instancia residente:** bandeja y `--gui` mantienen el mutex `Local\MonSelect.Resident`. Si ya existe, salen; `--gui` muestra «MonSelect ya está corriendo.». También enumeran procesos mediante ToolHelp y rechazan `MonSelect.App.exe`, sin distinguir mayúsculas, con un MessageBox explicativo en ambos modos. Un error al verificar la instancia impide el arranque y se muestra. `--diagnose` y `--apply-now` no toman el mutex ni consultan procesos. El control de C# es una comprobación al iniciar: no impide que posteriormente se lance una versión C# sin esta protección.
3. **Cierre:** «Salir» ejecuta `Bootstrap::shutdown` explícitamente. Cancela las colocaciones automáticas y manuales con el mismo token, descarta trabajos pendientes y espera una barrera del worker hasta dos segundos; después detiene el watcher de reglas y los hooks. `WindowWatcher::stop` conserva sus esperas acotadas de dos segundos por hilo. El log se escribe sin búfer, cerrando el archivo por entrada; el cierre sincroniza con el último escritor antes de retirar el icono. Los callbacks globales y la suscripción de bandeja usan referencias débiles. `Drop` conserva el cierre como respaldo idempotente.
4. **Ventana minimizada u oculta:** `App::logic` drena comandos, actualiza tooltip y muestra globos sin depender de `App::ui`; las notificaciones solicitan una nueva llamada mediante `request_repaint`.
5. **Watcher:** errores al preparar el directorio, crear o registrar el watcher y errores del callback producen notas en el apply log y globos de bandeja. Los avisos anteriores a la creación del icono quedan pendientes hasta su inicialización.
6. **Diálogos:** mientras hay captura, creación o edición activa se deshabilitan las acciones principales, se rechaza otra apertura y se cancela el cierre de la ventana principal para conservar los cambios pendientes. La transición confirmada de captura a creación sigue habilitada.
7. **Manifiesto:** `build.rs` exige `manifest_required().expect(...)`; una compilación fallida o no intentada del recurso impide generar la aplicación sin manifiesto.

Validación sin ejecutar la aplicación: pruebas unitarias del workspace, Clippy para todos los targets con warnings como errores y formato. No se verificó la interacción con el escritorio real (mutex entre procesos, globos visibles, minimización o cierre durante una colocación).
