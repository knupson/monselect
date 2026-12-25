# Port de MonSelect.Core a Rust: etapa 1

El workspace es `rust/Cargo.toml`; la biblioteca es `monselect-core`. Sólo se modificó `rust/`.
Se conservaron las fronteras `WindowSystem`, `MonitorSystem`, `WindowDescriber` y `Delay`, junto con sus fakes.
No se implementaron GUI ni bandeja. La etapa 2 agrega el CLI de diagnóstico descripto al final.

## Compilación y verificación

Toolchain instalado: `stable-x86_64-pc-windows-msvc`, rustc `1.101.0`.
`rust-toolchain.toml` selecciona esa instalación existente. No se ejecutaron instaladores ni comandos `rustup`.
Desde `rust/`, en PowerShell:

```powershell
$env:PATH="$HOME\.cargo\bin;$env:PATH"
$env:CARGO_NET_OFFLINE='true'
cargo build --offline
cargo test --offline
cargo clippy --offline --all-targets -- -D warnings
cargo fmt --check
python verify_port.py
```

Hay **256 pruebas portadas de 20 archivos C# y 21 pruebas adicionales de compatibilidad y regresión**.
Las tres teorías mantienen todos sus `InlineData` dentro de bucles: paths ilegibles,
estados sin rect y combinaciones de marco DWM/bleed. No hay pruebas ignoradas.
Las comparaciones de estructuras Rust incluyen todos los campos y comparan las colecciones por contenido.
Los temporales de pruebas se crean y eliminan dentro de `rust/target/test-data`.
Los gates de las pruebas tienen un plazo de 2 segundos; la prueba de escritores concurrentes recibe
cada resultado con un plazo de 15 segundos, con cuatro escritores.
`verify_port.py` comprueba cada nombre original, su función Rust, esta tabla y la ausencia de `#[ignore]`.

## Persistencia y compatibilidad

Se usan las dependencias ya descargadas: `windows 0.101.0`, `regex 1.13.2`,
`fancy-regex 0.22.0`, `yaml-rust2 0.13.2`, `thiserror 2.0.24` y `tempfile 3.27.0` para pruebas.
No se agregaron crates. La actualización del pedido autoriza el árbol de nodos YAML del esqueleto;
no se agregó `serde` ni se usó `serde_yaml`.
La metadata local de `yaml-rust2` identifica el repositorio
<https://github.com/Ethiraric/yaml-rust2>. No se pudo comprobar el estado actual de crates.io sin red.

El lector YAML conserva los escalares textuales como `YamlDotNet.YamlStream`, incluyendo ceros iniciales,
mayúsculas y `~`. Resuelve anclas y mantiene el orden de inserción de monitores y reglas.
El escritor usa UTF-8 sin BOM, CRLF y el mismo orden, sangrado, comillas y campos opcionales del C#.
La prueba adicional de renderizado compara los bytes, con caracteres españoles y un emoji.
Una actualización sin cambios, una migración diferida y un healer sin cambios preservan todos los bytes originales.
Un cambio real vuelve a generar el documento entero, igual que el C#: los comentarios no sobreviven a ese guardado.

`update` relee bajo el mutex Win32 `Local\MonSelect.Rules.<SHA256>`, calculado sobre el path absoluto
convertido a mayúsculas y codificado en UTF-8, con el mismo plazo de 10 segundos y aceptación de mutex abandonado.
`save` mantiene el backup `.bak` y escribe mediante temporal y reemplazo.
Los registros de borderless conservan el esquema JSON de C# y los ticks locales del inicio del proceso.

## Correcciones históricas conservadas

Se revisó `git log -15 -p -- src/MonSelect.Core`. Las correcciones quedan así:

| Commit C# | Comportamiento conservado |
| --- | --- |
| `20b04f9` | Descarta popups sin caption; clasifica borderless con el estilo original sólo si coinciden PID e inicio. |
| `24b2d91` | Filtra ocultas, hijas, owned y toolwindows; APPWINDOW no rescata ocultas/hijas. Hooks puntuales SHOW/FOREGROUND/DESTROY; olvida HWND destruidos y distingue procesos reciclados. |
| `1ebb9f6` | Restaura sobre el destino antes de maximizar cuando cambia de monitor; evita el paso si ya está en destino. |
| `1907e31` | Captura Squirrel y MSIX con comodín sólo en la versión; conserva ejecutable, arquitectura y publisher. |
| `d2eed07` | Resolución exacta, panel+UID inequívoco y fallback; healer; rect v2 relativo y migración v1 diferida si falta el monitor; retry compara bleed expandido. |
| `99b738d` | Update fresco bajo mutex, guardado atómico y backup rotativo. |
| `0d8830d` | Captura exe+class; título/cmdline opt-in, título estable sin anclar y sólo argumentos; UTF-8. |
| `2dd2677` | Mide bleed uniforme contra el hijo visible mayor; override explícito; captura encoge y colocación expande. |
| `c760895` | Normal se verifica contra el rect visible. |
| `26364af` | Captura, alias inverso y aplicación de una regla específica sin prioridad ni gate de ya colocada. |
| `f811523` | Esquinas cuadradas al colocar en estado normal. |
| `9873fb8` | No cachea una lectura fallida del exe/command line. |
| `bb020bc` | No recoloca en cada cambio de foco; reload/force permiten reaplicar. |
| `1693a1b` | Convierte rect visible a externo con el marco DWM observado. |
| `2785b71` | Notifica cada entrada del log aunque se llene el buffer circular; watchdog rearma hooks silenciosos. |

## Diferencias y límites conocidos

- La API del motor es síncrona y usa `Cancellation`, con espera cancelable mediante `Condvar`, en lugar de `Task`/`CancellationToken`.
  El watcher mantiene dos hilos separados y serializa la colocación; los consumidores nuevos deben usar ese worker para las mutaciones.
  `WindowWatcher::start` recibe los callbacks al construirlo, y `Drop`/`stop` reemplazan `Dispose`.
- Los errores recuperables cruzan los traits como `Result`, no como excepciones .NET. Los mensajes propios de formato conservan
  el sentido del C#, pero los detalles de errores del parser, regex, sistema y log no incluyen los nombres de excepciones .NET.
  `ApplyEntry.at` usa `SystemTime`: conserva el instante, sin guardar el offset de `DateTimeOffset`.
  Los panics de programación no son errores recuperables del motor; el worker del watcher sí los contiene y registra.
- Se respetó el código y los tests ante una discrepancia del README: **title siempre es regex**, sensible a mayúsculas,
  sin quitar barras; cmdline es substring sin distinguir mayúsculas salvo `/regex/`; exe literal normaliza separadores,
  y `/regex/` sobre exe ignora mayúsculas sin normalizar el path observado. Class y AUMID son exactos.
- El matcher y la validación usan `fancy-regex 0.22`: admiten lookaround y backreferences.
  Se adapta `$` para aceptar también la posición anterior a un LF final, sin recortar el sujeto,
  conservando escapes, clases y el modo multiline. El presupuesto de 100 ms de .NET se aproxima con
  **1.000.000 de pasos de backtracking**; agotarlo devuelve no-match. No es un timeout de reloj equivalente:
  el costo depende del patrón, el texto y el equipo. La prueba de agotamiento comprueba el error del motor.
  Continúan fuera de alcance los grupos balanceados, la resta de clases y opciones exclusivas de .NET como `(?n)`.
  Las categorías Unicode, límites de palabra y otros detalles exclusivos de ambos motores pueden diferir.
- La lectura PEB reserva exactamente los bytes informados y decodifica sólo unidades UTF-16 completas,
  como C#. `rules::load` devuelve el conjunto vacío ante un archivo ausente y conserva los otros errores de I/O.
  Los estilos reemplazan UTF-8 inválido antes de validar JSON, y descartan contenido corrupto sin impedir el arranque.
  Los nombres GDI se buscan sin distinguir mayúsculas; la deduplicación de alias usa la misma comparación que su consulta.
- Los ticks de inicio usan `FileTimeToSystemTime` / `SystemTimeToTzSpecificLocalTimeEx` /
  `SystemTimeToFileTime`, con reglas históricas de DST y conservando la fracción de 100 ns.
  Las pruebas usan una zona explícita y fechas anteriores y posteriores al cambio de reglas de 2007;
  no cambian la zona del equipo ni requieren ventanas reales.
- Los fixtures del healer y la migración conservan el YAML literal de los tests C#; los no-op verifican
  igualdad de bytes y ausencia de `.bak`. El test de `WindowState` usa variantes reales, match exhaustivo
  y ordinales: agregar o renombrar variantes impide compilar; cambiar su orden hace fallar el test.
- Las comparaciones de paths/alias sin distinguir mayúsculas usan el uppercase Unicode de Rust.
  Para entradas ASCII coinciden; los casos de expansión Unicode, por ejemplo `ß`, pueden diferir de `OrdinalIgnoreCase` .NET.
  También pueden variar las tablas Unicode entre runtimes. Los strings Rust son UTF-8 válido y no representan surrogates aislados de .NET.
- Los enums Rust son cerrados: se admiten los nombres y números correspondientes a variantes existentes;
  los números fuera de rango y las combinaciones de nombres que `Enum.TryParse` pudiera aceptar se rechazan al leer.
  El lector rechaza anclas YAML autorreferenciales; el esquema de reglas no requiere estructuras recursivas.
  El lector de estilos valida JSON antes de leer sus nodos; propiedades JSON duplicadas se rechazan en lugar de tomar la última.
- La biblioteca está dirigida a Windows x64. `ProcessQuery` mantiene los offsets PEB x64 y rechaza WOW64/otras arquitecturas.
  Se llama directamente a `IsWow64Process2`, disponible en el Windows 11 objetivo; no se incluyó el fallback para Windows anterior a 10 1709.
  El watchdog usa `Instant` y el cierre del watcher conserva plazos acotados; no requiere fijar un delegate mediante GCHandle porque el callback es estático.

## Riesgos abiertos

La compilación valida los enlaces Win32, pero no se instalaron hooks ni se movieron ventanas reales para aceptar este port.
La enumeración de displays, lectura PEB, comportamiento de DWM y recuperación del watchdog necesitan aceptación sobre un escritorio real
al integrar las siguientes etapas. Las pruebas de motor y colocación usan fakes; no se tocó `%APPDATA%`, `src/`, `tests/` ni `publish/`.
No se comprobó crates.io por la restricción de red. No se hicieron commits por instrucción del pedido.

## Mapa de archivos del motor

Las rutas C# son relativas a `src/MonSelect.Core/`; las Rust, a `rust/monselect-core/src/`.
Las declaraciones Win32 usan los tipos oficiales de `windows`, en lugar de duplicar el marshalling C#.

| Archivo C# | Módulo / ubicación Rust |
| --- | --- |
| `Engine/ApplyLog.cs` | `engine.rs` |
| `Engine/RetryScheduler.cs` | `engine.rs` |
| `Engine/RuleEngine.cs` | `engine.rs` |
| `Engine/WindowWatcher.cs` | `engine/watcher.rs` |
| `Monitors/IMonitorSystem.cs` | `monitors.rs` |
| `Monitors/MonitorId.cs` | `monitors.rs` |
| `Monitors/MonitorInfo.cs` | `monitors.rs` |
| `Monitors/MonitorPath.cs` | `monitors.rs` |
| `Monitors/MonitorRegistry.cs` | `monitors.rs` |
| `Monitors/Win32MonitorSystem.cs` | `win32/native.rs` |
| `Rules/ConfigSeed.cs` | `rules.rs` |
| `Rules/MatchCriteria.cs` | `rules.rs` |
| `Rules/MonitorPathHealer.cs` | `rules.rs` |
| `Rules/Placement.cs` | `rules.rs` |
| `Rules/RectSpaceMigration.cs` | `rules.rs` |
| `Rules/Rule.cs` | `rules.rs` |
| `Rules/RuleMatcher.cs` | `rules.rs` |
| `Rules/RuleSet.cs` | `rules.rs` |
| `Rules/RuleValidation.cs` | `rules.rs` |
| `Rules/WindowToRule.cs` | `rules.rs` |
| `Rules/YamlStore.cs` | `rules/yaml_store.rs; rules/yaml_store/node_tree.rs` |
| `Win32/DisplayConfig.cs` | `win32/native.rs (SDK windows)` |
| `Win32/NativeMethods.cs` | `win32/native.rs (SDK windows)` |
| `Win32/NativeTypes.cs` | `win32.rs` |
| `Win32/ProcessQuery.cs` | `win32/native.rs (SDK windows)` |
| `Windows/BoundedWindowSystem.cs` | `windows.rs` |
| `Windows/IWindowSystem.cs` | `windows.rs` |
| `Windows/PlacementCalculator.cs` | `windows.rs` |
| `Windows/StyleStore.cs` | `windows.rs` |
| `Windows/TargetPlacement.cs` | `windows.rs` |
| `Windows/Win32WindowSystem.cs` | `win32/native.rs` |
| `Windows/WindowInfo.cs` | `windows.rs` |
| `Windows/WindowPlacer.cs` | `windows.rs` |
| `Windows/WindowProbe.cs` | `win32/native.rs` |
| `Windows/WindowState.cs` | `windows.rs` |

Los fakes `FakeWindowSystem.cs` y `FakeMonitorSystem.cs` se portaron a `tests/support/mod.rs`.
Los probes y delays específicos de pruebas viven en sus respectivos módulos de pruebas.

## Mapa de las 256 pruebas originales

Cada fila representa un `[Fact]` o `[Theory]`. Las rutas C# son relativas a `tests/MonSelect.Core.Tests/`;
las Rust, a `rust/monselect-core/`. Las teorías conservan todos los casos en la misma función.

| Archivo C# | Test C# | Test Rust |
| --- | --- | --- |
| `BoundedWindowSystemTests.cs` | `Abandons_a_call_that_never_returns_within_budget` | `tests/bounded_window_system_tests.rs::abandons_a_call_that_never_returns_within_budget` |
| `BoundedWindowSystemTests.cs` | `Rejects_a_second_call_against_the_same_handle_while_the_first_is_stuck` | `tests/bounded_window_system_tests.rs::rejects_a_second_call_against_the_same_handle_while_the_first_is_stuck` |
| `BoundedWindowSystemTests.cs` | `A_stuck_window_does_not_block_calls_against_a_different_window` | `tests/bounded_window_system_tests.rs::a_stuck_window_does_not_block_calls_against_a_different_window` |
| `BoundedWindowSystemTests.cs` | `Recovers_once_the_abandoned_call_actually_returns` | `tests/bounded_window_system_tests.rs::recovers_once_the_abandoned_call_actually_returns` |
| `BoundedWindowSystemTests.cs` | `Propagates_the_inner_exception_type_when_the_call_fails_fast` | `tests/bounded_window_system_tests.rs::propagates_the_inner_exception_type_when_the_call_fails_fast` |
| `BoundedWindowSystemTests.cs` | `Forwards_reads_and_fast_writes_to_the_inner_system_unchanged` | `tests/bounded_window_system_tests.rs::forwards_reads_and_fast_writes_to_the_inner_system_unchanged` |
| `CaptureRoundTripTests.cs` | `Capturing_then_applying_reproduces_the_exact_visible_pixels` | `tests/capture_round_trip_tests.rs::capturing_then_applying_reproduces_the_exact_visible_pixels` |
| `ConfigSeedTests.cs` | `Seeds_one_alias_per_connected_monitor` | `tests/config_seed_tests.rs::seeds_one_alias_per_connected_monitor` |
| `ConfigSeedTests.cs` | `Aliases_are_short_lowercase_and_unique` | `tests/config_seed_tests.rs::aliases_are_short_lowercase_and_unique` |
| `ConfigSeedTests.cs` | `The_primary_monitor_is_aliased_primary` | `tests/config_seed_tests.rs::the_primary_monitor_is_aliased_primary` |
| `ConfigSeedTests.cs` | `Each_alias_carries_the_full_device_path` | `tests/config_seed_tests.rs::each_alias_carries_the_full_device_path` |
| `ConfigSeedTests.cs` | `The_seed_has_no_rules` | `tests/config_seed_tests.rs::the_seed_has_no_rules` |
| `ConfigSeedTests.cs` | `A_fresh_config_is_born_with_monitor_relative_rects` | `tests/config_seed_tests.rs::a_fresh_config_is_born_with_monitor_relative_rects` |
| `ConfigSeedTests.cs` | `Seeding_with_no_monitors_yields_an_empty_set` | `tests/config_seed_tests.rs::seeding_with_no_monitors_yields_an_empty_set` |
| `MonitorPathHealerTests.cs` | `Rewrites_a_stale_path_onto_the_live_one` | `tests/monitor_path_healer_tests.rs::rewrites_a_stale_path_onto_the_live_one` |
| `MonitorPathHealerTests.cs` | `Keeps_the_alias_its_handwritten_label_and_the_rules_that_point_at_it` | `tests/monitor_path_healer_tests.rs::keeps_the_alias_its_handwritten_label_and_the_rules_that_point_at_it` |
| `MonitorPathHealerTests.cs` | `Reports_every_path_it_healed` | `tests/monitor_path_healer_tests.rs::reports_every_path_it_healed` |
| `MonitorPathHealerTests.cs` | `Leaves_the_file_untouched_when_every_path_already_matches` | `tests/monitor_path_healer_tests.rs::leaves_the_file_untouched_when_every_path_already_matches` |
| `MonitorPathHealerTests.cs` | `Leaves_alone_an_alias_whose_panel_is_not_connected` | `tests/monitor_path_healer_tests.rs::leaves_alone_an_alias_whose_panel_is_not_connected` |
| `MonitorPathHealerTests.cs` | `Leaves_alone_an_alias_whose_stable_key_is_ambiguous` | `tests/monitor_path_healer_tests.rs::leaves_alone_an_alias_whose_stable_key_is_ambiguous` |
| `MonitorPathHealerTests.cs` | `Heals_every_stale_alias_in_one_pass` | `tests/monitor_path_healer_tests.rs::heals_every_stale_alias_in_one_pass` |
| `MonitorPathHealerTests.cs` | `Does_nothing_when_there_is_no_config_file_yet` | `tests/monitor_path_healer_tests.rs::does_nothing_when_there_is_no_config_file_yet` |
| `MonitorPathHealerTests.cs` | `Refreshes_a_generated_label_that_went_stale` | `tests/monitor_path_healer_tests.rs::refreshes_a_generated_label_that_went_stale` |
| `MonitorPathHealerTests.cs` | `Never_overwrites_a_label_that_a_person_wrote` | `tests/monitor_path_healer_tests.rs::never_overwrites_a_label_that_a_person_wrote` |
| `MonitorPathHealerTests.cs` | `Refreshes_a_stale_label_even_when_the_path_is_already_exact` | `tests/monitor_path_healer_tests.rs::refreshes_a_stale_label_even_when_the_path_is_already_exact` |
| `MonitorPathHealerTests.cs` | `Marks_the_primary_monitor_in_a_refreshed_label` | `tests/monitor_path_healer_tests.rs::marks_the_primary_monitor_in_a_refreshed_label` |
| `MonitorPathTests.cs` | `The_stable_key_survives_a_change_of_adapter_instance` | `tests/monitor_path_tests.rs::the_stable_key_survives_a_change_of_adapter_instance` |
| `MonitorPathTests.cs` | `The_stable_key_is_not_null_for_a_well_formed_path` | `tests/monitor_path_tests.rs::the_stable_key_is_not_null_for_a_well_formed_path` |
| `MonitorPathTests.cs` | `Two_identical_panels_on_different_ports_have_different_keys` | `tests/monitor_path_tests.rs::two_identical_panels_on_different_ports_have_different_keys` |
| `MonitorPathTests.cs` | `Different_panels_on_the_same_port_have_different_keys` | `tests/monitor_path_tests.rs::different_panels_on_the_same_port_have_different_keys` |
| `MonitorPathTests.cs` | `The_key_ignores_case_like_the_rest_of_the_path_comparisons` | `tests/monitor_path_tests.rs::the_key_ignores_case_like_the_rest_of_the_path_comparisons` |
| `MonitorPathTests.cs` | `An_unparseable_path_has_no_stable_key` | `tests/monitor_path_tests.rs::an_unparseable_path_has_no_stable_key` |
| `MonitorPathTests.cs` | `A_uid_that_is_not_a_number_is_not_a_uid` | `tests/monitor_path_tests.rs::a_uid_that_is_not_a_number_is_not_a_uid` |
| `MonitorRegistryTests.cs` | `Resolves_a_connected_monitor_by_device_path` | `tests/monitor_registry_tests.rs::resolves_a_connected_monitor_by_device_path` |
| `MonitorRegistryTests.cs` | `Device_paths_compare_case_insensitively` | `tests/monitor_registry_tests.rs::device_paths_compare_case_insensitively` |
| `MonitorRegistryTests.cs` | `Skip_returns_null_when_the_monitor_is_absent` | `tests/monitor_registry_tests.rs::skip_returns_null_when_the_monitor_is_absent` |
| `MonitorRegistryTests.cs` | `Primary_policy_falls_back_to_the_primary_monitor` | `tests/monitor_registry_tests.rs::primary_policy_falls_back_to_the_primary_monitor` |
| `MonitorRegistryTests.cs` | `Nearest_policy_picks_the_monitor_closest_to_the_anchor` | `tests/monitor_registry_tests.rs::nearest_policy_picks_the_monitor_closest_to_the_anchor` |
| `MonitorRegistryTests.cs` | `Nearest_policy_handles_anchors_in_negative_coordinate_space` | `tests/monitor_registry_tests.rs::nearest_policy_handles_anchors_in_negative_coordinate_space` |
| `MonitorRegistryTests.cs` | `Primary_returns_the_flagged_monitor` | `tests/monitor_registry_tests.rs::primary_returns_the_flagged_monitor` |
| `MonitorRegistryTests.cs` | `Primary_returns_null_when_no_monitor_is_flagged` | `tests/monitor_registry_tests.rs::primary_returns_null_when_no_monitor_is_flagged` |
| `MonitorRegistryTests.cs` | `Resolves_a_monitor_whose_adapter_instance_changed` | `tests/monitor_registry_tests.rs::resolves_a_monitor_whose_adapter_instance_changed` |
| `MonitorRegistryTests.cs` | `Reports_when_the_match_came_from_the_stable_key_and_not_from_the_path` | `tests/monitor_registry_tests.rs::reports_when_the_match_came_from_the_stable_key_and_not_from_the_path` |
| `MonitorRegistryTests.cs` | `Reports_an_exact_path_match_as_exact` | `tests/monitor_registry_tests.rs::reports_an_exact_path_match_as_exact` |
| `MonitorRegistryTests.cs` | `An_exact_path_wins_over_another_monitor_with_the_same_stable_key` | `tests/monitor_registry_tests.rs::an_exact_path_wins_over_another_monitor_with_the_same_stable_key` |
| `MonitorRegistryTests.cs` | `Two_connected_monitors_with_the_same_stable_key_are_treated_as_absent` | `tests/monitor_registry_tests.rs::two_connected_monitors_with_the_same_stable_key_are_treated_as_absent` |
| `MonitorRegistryTests.cs` | `A_stable_key_tie_still_honours_the_if_missing_policy` | `tests/monitor_registry_tests.rs::a_stable_key_tie_still_honours_the_if_missing_policy` |
| `MonitorRegistryTests.cs` | `A_path_without_a_stable_key_only_matches_exactly` | `tests/monitor_registry_tests.rs::a_path_without_a_stable_key_only_matches_exactly` |
| `MonitorRegistryTests.cs` | `Reports_a_policy_fallback_as_fallback` | `tests/monitor_registry_tests.rs::reports_a_policy_fallback_as_fallback` |
| `NativeTypesTests.cs` | `Rect_computes_width_and_height` | `tests/native_types_tests.rs::rect_computes_width_and_height` |
| `NativeTypesTests.cs` | `Rect_with_zero_area_is_empty` | `tests/native_types_tests.rs::rect_with_zero_area_is_empty` |
| `NativeTypesTests.cs` | `Recognises_the_measured_borderless_style` | `tests/native_types_tests.rs::recognises_the_measured_borderless_style` |
| `NativeTypesTests.cs` | `A_normal_overlapped_window_is_not_borderless` | `tests/native_types_tests.rs::a_normal_overlapped_window_is_not_borderless` |
| `NativeTypesTests.cs` | `Stripping_borders_produces_a_borderless_style_and_keeps_the_rest` | `tests/native_types_tests.rs::stripping_borders_produces_a_borderless_style_and_keeps_the_rest` |
| `NativeTypesTests.cs` | `Stripping_borders_twice_changes_nothing_further` | `tests/native_types_tests.rs::stripping_borders_twice_changes_nothing_further` |
| `NativeTypesTests.cs` | `An_invisible_window_is_never_an_application_window` | `tests/native_types_tests.rs::an_invisible_window_is_never_an_application_window` |
| `NativeTypesTests.cs` | `A_visible_owned_window_is_not_an_application_window` | `tests/native_types_tests.rs::a_visible_owned_window_is_not_an_application_window` |
| `NativeTypesTests.cs` | `A_visible_toolwindow_is_not_an_application_window` | `tests/native_types_tests.rs::a_visible_toolwindow_is_not_an_application_window` |
| `NativeTypesTests.cs` | `WS_EX_APPWINDOW_wins_over_owner_and_toolwindow` | `tests/native_types_tests.rs::ws_ex_appwindow_wins_over_owner_and_toolwindow` |
| `NativeTypesTests.cs` | `But_WS_EX_APPWINDOW_cannot_resurrect_a_window_that_is_not_visible` | `tests/native_types_tests.rs::but_ws_ex_appwindow_cannot_resurrect_a_window_that_is_not_visible` |
| `NativeTypesTests.cs` | `A_plain_visible_top_level_window_is_an_application_window` | `tests/native_types_tests.rs::a_plain_visible_top_level_window_is_an_application_window` |
| `NativeTypesTests.cs` | `A_child_window_is_never_an_application_window` | `tests/native_types_tests.rs::a_child_window_is_never_an_application_window` |
| `NativeTypesTests.cs` | `Not_even_WS_EX_APPWINDOW_rescues_a_child_window` | `tests/native_types_tests.rs::not_even_ws_ex_appwindow_rescues_a_child_window` |
| `NativeTypesTests.cs` | `A_popup_without_a_title_bar_is_not_an_application_window` | `tests/native_types_tests.rs::a_popup_without_a_title_bar_is_not_an_application_window` |
| `NativeTypesTests.cs` | `A_popup_that_does_have_a_title_bar_is_an_application_window` | `tests/native_types_tests.rs::a_popup_that_does_have_a_title_bar_is_an_application_window` |
| `NativeTypesTests.cs` | `A_window_without_a_title_bar_that_is_not_a_popup_stays_an_application_window` | `tests/native_types_tests.rs::a_window_without_a_title_bar_that_is_not_a_popup_stays_an_application_window` |
| `NativeTypesTests.cs` | `WS_EX_APPWINDOW_wins_over_a_popup_without_a_title_bar` | `tests/native_types_tests.rs::ws_ex_appwindow_wins_over_a_popup_without_a_title_bar` |
| `PlacementCalculatorTests.cs` | `Maximized_targets_the_work_area_so_the_taskbar_stays_visible` | `tests/placement_calculator_tests.rs::maximized_targets_the_work_area_so_the_taskbar_stays_visible` |
| `PlacementCalculatorTests.cs` | `Maximized_puts_the_restore_rect_inside_the_target_monitor` | `tests/placement_calculator_tests.rs::maximized_puts_the_restore_rect_inside_the_target_monitor` |
| `PlacementCalculatorTests.cs` | `Maximized_preserves_the_current_window_size_in_the_restore_rect` | `tests/placement_calculator_tests.rs::maximized_preserves_the_current_window_size_in_the_restore_rect` |
| `PlacementCalculatorTests.cs` | `Borderless_targets_the_full_monitor_and_strips_the_frame` | `tests/placement_calculator_tests.rs::borderless_targets_the_full_monitor_and_strips_the_frame` |
| `PlacementCalculatorTests.cs` | `Borderless_reproduces_the_rect_measured_on_RustDesk` | `tests/placement_calculator_tests.rs::borderless_reproduces_the_rect_measured_on_rust_desk` |
| `PlacementCalculatorTests.cs` | `Minimized_still_moves_the_restore_rect_to_the_target_monitor` | `tests/placement_calculator_tests.rs::minimized_still_moves_the_restore_rect_to_the_target_monitor` |
| `PlacementCalculatorTests.cs` | `Normal_without_an_explicit_rect_centres_the_current_size_on_the_monitor` | `tests/placement_calculator_tests.rs::normal_without_an_explicit_rect_centres_the_current_size_on_the_monitor` |
| `PlacementCalculatorTests.cs` | `Normal_with_an_explicit_rect_uses_it_verbatim` | `tests/placement_calculator_tests.rs::normal_with_an_explicit_rect_uses_it_verbatim` |
| `PlacementCalculatorTests.cs` | `Works_on_a_monitor_whose_origin_is_negative` | `tests/placement_calculator_tests.rs::works_on_a_monitor_whose_origin_is_negative` |
| `PlacementCalculatorTests.cs` | `A_window_larger_than_the_target_monitor_is_clamped_to_the_work_area` | `tests/placement_calculator_tests.rs::a_window_larger_than_the_target_monitor_is_clamped_to_the_work_area` |
| `PlacementCalculatorTests.cs` | `An_explicit_rect_is_ignored_for_states_other_than_normal` | `tests/placement_calculator_tests.rs::an_explicit_rect_is_ignored_for_states_other_than_normal` |
| `PlacementCalculatorTests.cs` | `A_monitor_relative_rect_is_translated_by_the_monitor_origin` | `tests/placement_calculator_tests.rs::a_monitor_relative_rect_is_translated_by_the_monitor_origin` |
| `PlacementCalculatorTests.cs` | `A_monitor_relative_rect_follows_the_panel_when_it_moves` | `tests/placement_calculator_tests.rs::a_monitor_relative_rect_follows_the_panel_when_it_moves` |
| `PlacementCalculatorTests.cs` | `A_desktop_rect_is_still_used_verbatim` | `tests/placement_calculator_tests.rs::a_desktop_rect_is_still_used_verbatim` |
| `PlacementCalculatorTests.cs` | `The_computation_is_deterministic` | `tests/placement_calculator_tests.rs::the_computation_is_deterministic` |
| `RectSpaceMigrationTests.cs` | `Converts_a_desktop_rect_into_monitor_coordinates` | `tests/rect_space_migration_tests.rs::converts_a_desktop_rect_into_monitor_coordinates` |
| `RectSpaceMigrationTests.cs` | `Raises_the_file_version_so_the_engine_reads_the_new_space` | `tests/rect_space_migration_tests.rs::raises_the_file_version_so_the_engine_reads_the_new_space` |
| `RectSpaceMigrationTests.cs` | `The_window_lands_where_it_landed_before_the_migration` | `tests/rect_space_migration_tests.rs::the_window_lands_where_it_landed_before_the_migration` |
| `RectSpaceMigrationTests.cs` | `Reports_what_it_converted` | `tests/rect_space_migration_tests.rs::reports_what_it_converted` |
| `RectSpaceMigrationTests.cs` | `Refuses_to_migrate_when_a_rule_points_at_a_monitor_that_is_not_connected` | `tests/rect_space_migration_tests.rs::refuses_to_migrate_when_a_rule_points_at_a_monitor_that_is_not_connected` |
| `RectSpaceMigrationTests.cs` | `Leaves_an_already_migrated_file_untouched` | `tests/rect_space_migration_tests.rs::leaves_an_already_migrated_file_untouched` |
| `RectSpaceMigrationTests.cs` | `Migrates_a_file_whose_rules_have_no_rect_at_all` | `tests/rect_space_migration_tests.rs::migrates_a_file_whose_rules_have_no_rect_at_all` |
| `RectSpaceMigrationTests.cs` | `Does_nothing_when_there_is_no_config_file_yet` | `tests/rect_space_migration_tests.rs::does_nothing_when_there_is_no_config_file_yet` |
| `RetrySchedulerTests.cs` | `Stops_after_one_attempt_when_the_app_cooperates` | `tests/retry_scheduler_tests.rs::stops_after_one_attempt_when_the_app_cooperates` |
| `RetrySchedulerTests.cs` | `Retries_until_a_stubborn_app_gives_up` | `tests/retry_scheduler_tests.rs::retries_until_a_stubborn_app_gives_up` |
| `RetrySchedulerTests.cs` | `Gives_up_after_the_budget_and_reports_what_it_saw` | `tests/retry_scheduler_tests.rs::gives_up_after_the_budget_and_reports_what_it_saw` |
| `RetrySchedulerTests.cs` | `Honours_the_configured_schedule` | `tests/retry_scheduler_tests.rs::honours_the_configured_schedule` |
| `RetrySchedulerTests.cs` | `An_empty_expected_rect_means_a_single_attempt` | `tests/retry_scheduler_tests.rs::an_empty_expected_rect_means_a_single_attempt` |
| `RetrySchedulerTests.cs` | `Stops_immediately_when_the_window_never_existed` | `tests/retry_scheduler_tests.rs::stops_immediately_when_the_window_never_existed` |
| `RetrySchedulerTests.cs` | `Stops_when_the_window_disappears_after_an_attempt_has_run` | `tests/retry_scheduler_tests.rs::stops_when_the_window_disappears_after_an_attempt_has_run` |
| `RetrySchedulerTests.cs` | `Cancellation_during_the_wait_produces_an_outcome_not_an_exception` | `tests/retry_scheduler_tests.rs::cancellation_during_the_wait_produces_an_outcome_not_an_exception` |
| `RetrySchedulerTests.cs` | `Cancellation_stops_the_retry_loop` | `tests/retry_scheduler_tests.rs::cancellation_stops_the_retry_loop` |
| `RetrySchedulerTests.cs` | `Maximized_settles_on_the_first_attempt_despite_the_DWM_invisible_resize_border` | `tests/retry_scheduler_tests.rs::maximized_settles_on_the_first_attempt_despite_the_dwm_invisible_resize_border` |
| `RetrySchedulerTests.cs` | `Maximized_keeps_retrying_if_the_show_state_never_actually_becomes_maximized` | `tests/retry_scheduler_tests.rs::maximized_keeps_retrying_if_the_show_state_never_actually_becomes_maximized` |
| `RetrySchedulerTests.cs` | `Maximized_keeps_retrying_if_it_lands_maximized_on_the_wrong_monitor` | `tests/retry_scheduler_tests.rs::maximized_keeps_retrying_if_it_lands_maximized_on_the_wrong_monitor` |
| `RetrySchedulerTests.cs` | `Normal_still_requires_the_exact_rect_and_ignores_a_near_miss` | `tests/retry_scheduler_tests.rs::normal_still_requires_the_exact_rect_and_ignores_a_near_miss` |
| `RuleEngineTests.cs` | `A_window_with_no_matching_rule_is_left_alone` | `tests/rule_engine_tests.rs::a_window_with_no_matching_rule_is_left_alone` |
| `RuleEngineTests.cs` | `A_matching_rule_places_the_window_and_logs_it` | `tests/rule_engine_tests.rs::a_matching_rule_places_the_window_and_logs_it` |
| `RuleEngineTests.cs` | `A_maximized_window_is_applied_despite_the_DWM_invisible_resize_border` | `tests/rule_engine_tests.rs::a_maximized_window_is_applied_despite_the_dwm_invisible_resize_border` |
| `RuleEngineTests.cs` | `A_missing_monitor_with_skip_does_not_place_the_window` | `tests/rule_engine_tests.rs::a_missing_monitor_with_skip_does_not_place_the_window` |
| `RuleEngineTests.cs` | `A_missing_monitor_with_primary_falls_back` | `tests/rule_engine_tests.rs::a_missing_monitor_with_primary_falls_back` |
| `RuleEngineTests.cs` | `An_alias_that_is_not_declared_is_skipped_and_logged` | `tests/rule_engine_tests.rs::an_alias_that_is_not_declared_is_skipped_and_logged` |
| `RuleEngineTests.cs` | `A_stale_monitor_path_still_places_the_window_and_says_so_in_the_log` | `tests/rule_engine_tests.rs::a_stale_monitor_path_still_places_the_window_and_says_so_in_the_log` |
| `RuleEngineTests.cs` | `Apply_all_places_every_matching_window` | `tests/rule_engine_tests.rs::apply_all_places_every_matching_window` |
| `RuleEngineTests.cs` | `Apply_first_only_places_the_first_window_of_a_process` | `tests/rule_engine_tests.rs::apply_first_only_places_the_first_window_of_a_process` |
| `RuleEngineTests.cs` | `Apply_rotate_cycles_through_the_monitor_list` | `tests/rule_engine_tests.rs::apply_rotate_cycles_through_the_monitor_list` |
| `RuleEngineTests.cs` | `A_window_that_never_settles_is_logged_as_resisted` | `tests/rule_engine_tests.rs::a_window_that_never_settles_is_logged_as_resisted` |
| `RuleEngineTests.cs` | `An_exception_in_the_pipeline_is_logged_instead_of_escaping` | `tests/rule_engine_tests.rs::an_exception_in_the_pipeline_is_logged_instead_of_escaping` |
| `RuleEngineTests.cs` | `UpdateRules_lets_a_first_mode_rule_place_again_for_a_process_it_already_saw` | `tests/rule_engine_tests.rs::update_rules_lets_a_first_mode_rule_place_again_for_a_process_it_already_saw` |
| `RuleEngineTests.cs` | `ApplyRuleAsync_places_only_windows_matching_that_specific_rule` | `tests/rule_engine_tests.rs::apply_rule_async_places_only_windows_matching_that_specific_rule` |
| `RuleEngineTests.cs` | `ApplyRuleAsync_ignores_the_rules_priority_and_the_already_placed_gate` | `tests/rule_engine_tests.rs::apply_rule_async_ignores_the_rules_priority_and_the_already_placed_gate` |
| `RuleEngineTests.cs` | `A_rule_with_bleed_settles_on_the_first_attempt` | `tests/rule_engine_tests.rs::a_rule_with_bleed_settles_on_the_first_attempt` |
| `RuleEngineTests.cs` | `A_version_2_ruleset_reads_the_rect_as_an_offset_inside_its_monitor` | `tests/rule_engine_tests.rs::a_version_2_ruleset_reads_the_rect_as_an_offset_inside_its_monitor` |
| `RuleEngineTests.cs` | `A_version_1_ruleset_keeps_reading_the_rect_as_desktop_coordinates` | `tests/rule_engine_tests.rs::a_version_1_ruleset_keeps_reading_the_rect_as_desktop_coordinates` |
| `RuleEngineTests.cs` | `A_minimized_rule_with_bleed_still_takes_a_single_attempt` | `tests/rule_engine_tests.rs::a_minimized_rule_with_bleed_still_takes_a_single_attempt` |
| `RuleEngineTests.cs` | `Auto_bleed_asks_the_probe_and_expands_the_placed_rect` | `tests/rule_engine_tests.rs::auto_bleed_asks_the_probe_and_expands_the_placed_rect` |
| `RuleEngineTests.cs` | `An_explicit_bleed_of_zero_never_expands_even_if_the_probe_would_measure_more` | `tests/rule_engine_tests.rs::an_explicit_bleed_of_zero_never_expands_even_if_the_probe_would_measure_more` |
| `RuleEngineTests.cs` | `An_explicit_bleed_overrides_the_probes_measurement` | `tests/rule_engine_tests.rs::an_explicit_bleed_overrides_the_probes_measurement` |
| `RuleEngineTests.cs` | `The_log_keeps_only_the_most_recent_entries` | `tests/rule_engine_tests.rs::the_log_keeps_only_the_most_recent_entries` |
| `RuleEngineTests.cs` | `An_invisible_window_is_ignored_before_any_rule_is_even_considered` | `tests/rule_engine_tests.rs::an_invisible_window_is_ignored_before_any_rule_is_even_considered` |
| `RuleEngineTests.cs` | `Forcing_a_reapply_does_not_reach_an_invisible_window_either` | `tests/rule_engine_tests.rs::forcing_a_reapply_does_not_reach_an_invisible_window_either` |
| `RuleEngineTests.cs` | `Testing_one_rule_from_the_GUI_skips_invisible_windows` | `tests/rule_engine_tests.rs::testing_one_rule_from_the_gui_skips_invisible_windows` |
| `RuleEngineTests.cs` | `A_visible_window_with_no_title_still_gets_placed` | `tests/rule_engine_tests.rs::a_visible_window_with_no_title_still_gets_placed` |
| `RuleEngineTests.cs` | `A_visible_popup_owned_by_the_app_is_ignored_even_though_it_matches` | `tests/rule_engine_tests.rs::a_visible_popup_owned_by_the_app_is_ignored_even_though_it_matches` |
| `RuleEngineTests.cs` | `A_destroyed_window_is_forgotten_so_a_recycled_handle_is_placed_again` | `tests/rule_engine_tests.rs::a_destroyed_window_is_forgotten_so_a_recycled_handle_is_placed_again` |
| `RuleEngineTests.cs` | `Apply_first_places_again_when_the_pid_is_recycled_by_a_new_instance` | `tests/rule_engine_tests.rs::apply_first_places_again_when_the_pid_is_recycled_by_a_new_instance` |
| `RuleMatcherTests.cs` | `An_empty_criteria_matches_anything` | `tests/rule_matcher_tests.rs::an_empty_criteria_matches_anything` |
| `RuleMatcherTests.cs` | `Exe_paths_compare_case_insensitively_and_normalise_separators` | `tests/rule_matcher_tests.rs::exe_paths_compare_case_insensitively_and_normalise_separators` |
| `RuleMatcherTests.cs` | `A_different_exe_does_not_match` | `tests/rule_matcher_tests.rs::a_different_exe_does_not_match` |
| `RuleMatcherTests.cs` | `Exe_wrapped_in_slashes_is_a_regex` | `tests/rule_matcher_tests.rs::exe_wrapped_in_slashes_is_a_regex` |
| `RuleMatcherTests.cs` | `An_exe_regex_keeps_matching_after_the_app_updates_itself` | `tests/rule_matcher_tests.rs::an_exe_regex_keeps_matching_after_the_app_updates_itself` |
| `RuleMatcherTests.cs` | `An_exe_regex_that_does_not_match_rejects_the_window` | `tests/rule_matcher_tests.rs::an_exe_regex_that_does_not_match_rejects_the_window` |
| `RuleMatcherTests.cs` | `An_exe_regex_ignores_case_like_a_plain_exe_path_does` | `tests/rule_matcher_tests.rs::an_exe_regex_ignores_case_like_a_plain_exe_path_does` |
| `RuleMatcherTests.cs` | `An_invalid_exe_regex_matches_nothing_instead_of_throwing` | `tests/rule_matcher_tests.rs::an_invalid_exe_regex_matches_nothing_instead_of_throwing` |
| `RuleMatcherTests.cs` | `An_empty_exe_regex_is_not_a_wildcard` | `tests/rule_matcher_tests.rs::an_empty_exe_regex_is_not_a_wildcard` |
| `RuleMatcherTests.cs` | `A_plain_exe_path_is_never_read_as_a_regex` | `tests/rule_matcher_tests.rs::a_plain_exe_path_is_never_read_as_a_regex` |
| `RuleMatcherTests.cs` | `Cmdline_matches_as_a_substring_by_default` | `tests/rule_matcher_tests.rs::cmdline_matches_as_a_substring_by_default` |
| `RuleMatcherTests.cs` | `Cmdline_wrapped_in_slashes_is_a_regex` | `tests/rule_matcher_tests.rs::cmdline_wrapped_in_slashes_is_a_regex` |
| `RuleMatcherTests.cs` | `A_criterion_on_a_missing_field_never_matches` | `tests/rule_matcher_tests.rs::a_criterion_on_a_missing_field_never_matches` |
| `RuleMatcherTests.cs` | `Class_name_compares_exactly` | `tests/rule_matcher_tests.rs::class_name_compares_exactly` |
| `RuleMatcherTests.cs` | `Title_is_always_a_regex` | `tests/rule_matcher_tests.rs::title_is_always_a_regex` |
| `RuleMatcherTests.cs` | `An_invalid_title_regex_never_matches_instead_of_throwing` | `tests/rule_matcher_tests.rs::an_invalid_title_regex_never_matches_instead_of_throwing` |
| `RuleMatcherTests.cs` | `All_present_criteria_must_hold` | `tests/rule_matcher_tests.rs::all_present_criteria_must_hold` |
| `RuleMatcherTests.cs` | `The_first_matching_rule_wins_regardless_of_specificity` | `tests/rule_matcher_tests.rs::the_first_matching_rule_wins_regardless_of_specificity` |
| `RuleMatcherTests.cs` | `Disabled_rules_are_skipped` | `tests/rule_matcher_tests.rs::disabled_rules_are_skipped` |
| `RuleMatcherTests.cs` | `No_matching_rule_returns_null` | `tests/rule_matcher_tests.rs::no_matching_rule_returns_null` |
| `RuleMatcherTests.cs` | `Aumid_compares_exactly_when_present` | `tests/rule_matcher_tests.rs::aumid_compares_exactly_when_present` |
| `RuleSetAliasTests.cs` | `Finds_the_alias_declared_for_a_monitor_id` | `tests/rule_set_alias_tests.rs::finds_the_alias_declared_for_a_monitor_id` |
| `RuleSetAliasTests.cs` | `The_lookup_is_case_insensitive_like_MonitorId_equality` | `tests/rule_set_alias_tests.rs::the_lookup_is_case_insensitive_like_monitor_id_equality` |
| `RuleSetAliasTests.cs` | `An_unknown_monitor_returns_null` | `tests/rule_set_alias_tests.rs::an_unknown_monitor_returns_null` |
| `RuleValidationTests.cs` | `A_well_formed_rule_has_no_errors` | `tests/rule_validation_tests.rs::a_well_formed_rule_has_no_errors` |
| `RuleValidationTests.cs` | `An_unknown_monitor_alias_is_reported_by_name` | `tests/rule_validation_tests.rs::an_unknown_monitor_alias_is_reported_by_name` |
| `RuleValidationTests.cs` | `An_invalid_title_regex_is_reported` | `tests/rule_validation_tests.rs::an_invalid_title_regex_is_reported` |
| `RuleValidationTests.cs` | `A_valid_title_regex_has_no_error` | `tests/rule_validation_tests.rs::a_valid_title_regex_has_no_error` |
| `RuleValidationTests.cs` | `Rotate_with_fewer_than_two_monitors_is_rejected` | `tests/rule_validation_tests.rs::rotate_with_fewer_than_two_monitors_is_rejected` |
| `RuleValidationTests.cs` | `Rotate_with_two_or_more_monitors_is_accepted` | `tests/rule_validation_tests.rs::rotate_with_two_or_more_monitors_is_accepted` |
| `RuleValidationTests.cs` | `An_inverted_rect_is_rejected_with_the_YamlStore_message` | `tests/rule_validation_tests.rs::an_inverted_rect_is_rejected_with_the_yaml_store_message` |
| `RuleValidationTests.cs` | `A_well_formed_rect_has_no_error` | `tests/rule_validation_tests.rs::a_well_formed_rect_has_no_error` |
| `RuleValidationTests.cs` | `A_blank_name_is_rejected` | `tests/rule_validation_tests.rs::a_blank_name_is_rejected` |
| `RuleValidationTests.cs` | `No_monitor_at_all_is_rejected` | `tests/rule_validation_tests.rs::no_monitor_at_all_is_rejected` |
| `StyleStoreTests.cs` | `Remembers_and_returns_an_original_style` | `tests/style_store_tests.rs::remembers_and_returns_an_original_style` |
| `StyleStoreTests.cs` | `Forget_returns_the_record_and_removes_it` | `tests/style_store_tests.rs::forget_returns_the_record_and_removes_it` |
| `StyleStoreTests.cs` | `Forgetting_an_unknown_handle_returns_null` | `tests/style_store_tests.rs::forgetting_an_unknown_handle_returns_null` |
| `StyleStoreTests.cs` | `Remembering_the_same_handle_twice_keeps_the_first_style` | `tests/style_store_tests.rs::remembering_the_same_handle_twice_keeps_the_first_style` |
| `StyleStoreTests.cs` | `Survives_a_save_and_reload` | `tests/style_store_tests.rs::survives_a_save_and_reload` |
| `StyleStoreTests.cs` | `Loading_a_missing_file_yields_an_empty_store` | `tests/style_store_tests.rs::loading_a_missing_file_yields_an_empty_store` |
| `StyleStoreTests.cs` | `Loading_a_corrupt_file_yields_an_empty_store_instead_of_throwing` | `tests/style_store_tests.rs::loading_a_corrupt_file_yields_an_empty_store_instead_of_throwing` |
| `StyleStoreTests.cs` | `Saving_when_directory_cannot_be_created_does_not_throw` | `tests/style_store_tests.rs::saving_when_directory_cannot_be_created_does_not_throw` |
| `StyleStoreTests.cs` | `No_temporary_file_is_left_behind_after_successful_save` | `tests/style_store_tests.rs::no_temporary_file_is_left_behind_after_successful_save` |
| `WindowPlacerTests.cs` | `Maximized_sets_placement_without_calling_SetStyle_directly` | `tests/window_placer_tests.rs::maximized_sets_placement_without_calling_set_style_directly` |
| `WindowPlacerTests.cs` | `Borderless_strips_the_frame_before_setting_placement` | `tests/window_placer_tests.rs::borderless_strips_the_frame_before_setting_placement` |
| `WindowPlacerTests.cs` | `Borderless_leaves_the_window_without_caption_or_thickframe` | `tests/window_placer_tests.rs::borderless_leaves_the_window_without_caption_or_thickframe` |
| `WindowPlacerTests.cs` | `Borderless_records_the_original_style_for_reverting` | `tests/window_placer_tests.rs::borderless_records_the_original_style_for_reverting` |
| `WindowPlacerTests.cs` | `Applying_borderless_twice_keeps_the_first_original_style` | `tests/window_placer_tests.rs::applying_borderless_twice_keeps_the_first_original_style` |
| `WindowPlacerTests.cs` | `Revert_restores_the_original_style_and_clears_the_record` | `tests/window_placer_tests.rs::revert_restores_the_original_style_and_clears_the_record` |
| `WindowPlacerTests.cs` | `Revert_on_an_untouched_window_reports_that_it_did_nothing` | `tests/window_placer_tests.rs::revert_on_an_untouched_window_reports_that_it_did_nothing` |
| `WindowPlacerTests.cs` | `Minimized_moves_the_window_before_minimising_it` | `tests/window_placer_tests.rs::minimized_moves_the_window_before_minimising_it` |
| `WindowPlacerTests.cs` | `Bleed_expands_the_wanted_rect_on_all_four_sides_before_the_DWM_conversion` | `tests/window_placer_tests.rs::bleed_expands_the_wanted_rect_on_all_four_sides_before_the_dwm_conversion` |
| `WindowPlacerTests.cs` | `Zero_bleed_leaves_the_wanted_rect_untouched` | `tests/window_placer_tests.rs::zero_bleed_leaves_the_wanted_rect_untouched` |
| `WindowPlacerTests.cs` | `Bleed_and_the_DWM_frame_conversion_compose_instead_of_one_overriding_the_other` | `tests/window_placer_tests.rs::bleed_and_the_dwm_frame_conversion_compose_instead_of_one_overriding_the_other` |
| `WindowPlacerTests.cs` | `Applying_to_a_dead_handle_does_nothing_instead_of_throwing` | `tests/window_placer_tests.rs::applying_to_a_dead_handle_does_nothing_instead_of_throwing` |
| `WindowPlacerTests.cs` | `Reverting_a_dead_window_preserves_the_record_for_later_recovery` | `tests/window_placer_tests.rs::reverting_a_dead_window_preserves_the_record_for_later_recovery` |
| `WindowPlacerTests.cs` | `RevertAll_restores_every_live_borderless_window_and_reports_how_many` | `tests/window_placer_tests.rs::revert_all_restores_every_live_borderless_window_and_reports_how_many` |
| `WindowPlacerTests.cs` | `RevertAll_discards_records_for_windows_that_no_longer_exist` | `tests/window_placer_tests.rs::revert_all_discards_records_for_windows_that_no_longer_exist` |
| `WindowPlacerTests.cs` | `RevertAll_persists_the_cleared_store_to_disk` | `tests/window_placer_tests.rs::revert_all_persists_the_cleared_store_to_disk` |
| `WindowPlacerTests.cs` | `RevertAll_on_an_empty_store_does_nothing_and_reports_zero` | `tests/window_placer_tests.rs::revert_all_on_an_empty_store_does_nothing_and_reports_zero` |
| `WindowPlacerTests.cs` | `An_already_maximized_window_is_restored_onto_the_target_before_maximizing` | `tests/window_placer_tests.rs::an_already_maximized_window_is_restored_onto_the_target_before_maximizing` |
| `WindowPlacerTests.cs` | `A_window_that_is_not_maximized_is_placed_with_a_single_call` | `tests/window_placer_tests.rs::a_window_that_is_not_maximized_is_placed_with_a_single_call` |
| `WindowPlacerTests.cs` | `An_already_maximized_window_going_borderless_is_also_restored_first` | `tests/window_placer_tests.rs::an_already_maximized_window_going_borderless_is_also_restored_first` |
| `WindowPlacerTests.cs` | `An_already_maximized_window_that_is_already_on_the_target_takes_one_call` | `tests/window_placer_tests.rs::an_already_maximized_window_that_is_already_on_the_target_takes_one_call` |
| `WindowPlacerTests.cs` | `An_already_maximized_window_asked_to_go_normal_still_takes_one_call` | `tests/window_placer_tests.rs::an_already_maximized_window_asked_to_go_normal_still_takes_one_call` |
| `WindowPlacerTests.cs` | `A_window_that_is_not_visible_is_never_touched` | `tests/window_placer_tests.rs::a_window_that_is_not_visible_is_never_touched` |
| `WindowPlacerTests.cs` | `An_invisible_window_is_not_stripped_of_its_borders_either` | `tests/window_placer_tests.rs::an_invisible_window_is_not_stripped_of_its_borders_either` |
| `WindowProbeTests.cs` | `A_window_we_made_borderless_is_still_an_application_window` | `tests/window_probe_tests.rs::a_window_we_made_borderless_is_still_an_application_window` |
| `WindowProbeTests.cs` | `Without_that_record_the_same_window_is_an_auxiliary` | `tests/window_probe_tests.rs::without_that_record_the_same_window_is_an_auxiliary` |
| `WindowProbeTests.cs` | `A_record_from_another_process_instance_does_not_count` | `tests/window_probe_tests.rs::a_record_from_another_process_instance_does_not_count` |
| `WindowStateTests.cs` | `Defines_the_four_states_from_the_spec` | `tests/window_state_tests.rs::defines_the_four_states_from_the_spec` |
| `WindowToRuleTests.cs` | `Matches_on_exe_and_class_by_default` | `tests/window_to_rule_tests.rs::matches_on_exe_and_class_by_default` |
| `WindowToRuleTests.cs` | `Command_line_captures_only_the_arguments_not_the_quoted_exe_when_asked` | `tests/window_to_rule_tests.rs::command_line_captures_only_the_arguments_not_the_quoted_exe_when_asked` |
| `WindowToRuleTests.cs` | `A_process_launched_with_no_arguments_gets_no_command_line_criterion` | `tests/window_to_rule_tests.rs::a_process_launched_with_no_arguments_gets_no_command_line_criterion` |
| `WindowToRuleTests.cs` | `A_command_line_override_is_used_verbatim_instead_of_the_derived_arguments` | `tests/window_to_rule_tests.rs::a_command_line_override_is_used_verbatim_instead_of_the_derived_arguments` |
| `WindowToRuleTests.cs` | `Derives_an_unanchored_regex_from_the_stable_part_of_the_title_when_no_override_is_given` | `tests/window_to_rule_tests.rs::derives_an_unanchored_regex_from_the_stable_part_of_the_title_when_no_override_is_given` |
| `WindowToRuleTests.cs` | `The_derived_title_regex_only_escapes_regex_metacharacters_not_spaces` | `tests/window_to_rule_tests.rs::the_derived_title_regex_only_escapes_regex_metacharacters_not_spaces` |
| `WindowToRuleTests.cs` | `A_title_with_no_leading_letters_has_no_suggested_default` | `tests/window_to_rule_tests.rs::a_title_with_no_leading_letters_has_no_suggested_default` |
| `WindowToRuleTests.cs` | `A_title_override_is_used_verbatim_instead_of_the_derived_regex` | `tests/window_to_rule_tests.rs::a_title_override_is_used_verbatim_instead_of_the_derived_regex` |
| `WindowToRuleTests.cs` | `The_alias_and_state_are_taken_from_the_window` | `tests/window_to_rule_tests.rs::the_alias_and_state_are_taken_from_the_window` |
| `WindowToRuleTests.cs` | `A_normal_window_captures_the_visible_bounds_not_the_outer_bounds` | `tests/window_to_rule_tests.rs::a_normal_window_captures_the_visible_bounds_not_the_outer_bounds` |
| `WindowToRuleTests.cs` | `The_captured_rect_is_stored_relative_to_the_monitor_it_was_captured_on` | `tests/window_to_rule_tests.rs::the_captured_rect_is_stored_relative_to_the_monitor_it_was_captured_on` |
| `WindowToRuleTests.cs` | `A_rect_captured_on_a_monitor_at_the_desktop_origin_is_unchanged` | `tests/window_to_rule_tests.rs::a_rect_captured_on_a_monitor_at_the_desktop_origin_is_unchanged` |
| `WindowToRuleTests.cs` | `A_squirrel_app_is_captured_with_its_version_segment_wildcarded` | `tests/window_to_rule_tests.rs::a_squirrel_app_is_captured_with_its_version_segment_wildcarded` |
| `WindowToRuleTests.cs` | `A_captured_squirrel_rule_survives_the_next_update` | `tests/window_to_rule_tests.rs::a_captured_squirrel_rule_survives_the_next_update` |
| `WindowToRuleTests.cs` | `A_captured_squirrel_rule_does_not_match_another_app` | `tests/window_to_rule_tests.rs::a_captured_squirrel_rule_does_not_match_another_app` |
| `WindowToRuleTests.cs` | `A_store_app_keeps_its_publisher_id_and_wildcards_only_the_version` | `tests/window_to_rule_tests.rs::a_store_app_keeps_its_publisher_id_and_wildcards_only_the_version` |
| `WindowToRuleTests.cs` | `A_store_app_from_another_publisher_does_not_match` | `tests/window_to_rule_tests.rs::a_store_app_from_another_publisher_does_not_match` |
| `WindowToRuleTests.cs` | `A_path_with_no_version_segment_is_captured_verbatim` | `tests/window_to_rule_tests.rs::a_path_with_no_version_segment_is_captured_verbatim` |
| `WindowToRuleTests.cs` | `The_version_wildcard_can_be_turned_off` | `tests/window_to_rule_tests.rs::the_version_wildcard_can_be_turned_off` |
| `WindowToRuleTests.cs` | `A_window_whose_exe_could_not_be_read_captures_no_exe_criterion` | `tests/window_to_rule_tests.rs::a_window_whose_exe_could_not_be_read_captures_no_exe_criterion` |
| `WindowToRuleTests.cs` | `Only_normal_windows_carry_an_explicit_rect` | `tests/window_to_rule_tests.rs::only_normal_windows_carry_an_explicit_rect` |
| `WindowToRuleTests.cs` | `The_rule_name_comes_from_the_caller_not_the_window_title` | `tests/window_to_rule_tests.rs::the_rule_name_comes_from_the_caller_not_the_window_title` |
| `WindowToRuleTests.cs` | `A_captured_rect_is_shrunk_by_the_measured_bleed` | `tests/window_to_rule_tests.rs::a_captured_rect_is_shrunk_by_the_measured_bleed` |
| `WindowToRuleTests.cs` | `The_measured_bleed_is_recorded_explicitly_on_the_rule_not_as_auto` | `tests/window_to_rule_tests.rs::the_measured_bleed_is_recorded_explicitly_on_the_rule_not_as_auto` |
| `WindowToRuleTests.cs` | `Zero_bleed_does_not_shrink_the_captured_rect` | `tests/window_to_rule_tests.rs::zero_bleed_does_not_shrink_the_captured_rect` |
| `WindowToRuleTests.cs` | `An_unresolved_monitor_alias_throws_instead_of_writing_a_broken_rule` | `tests/window_to_rule_tests.rs::an_unresolved_monitor_alias_throws_instead_of_writing_a_broken_rule` |
| `YamlStoreTests.cs` | `Parses_monitor_aliases` | `tests/yaml_store_tests.rs::parses_monitor_aliases` |
| `YamlStoreTests.cs` | `Parses_all_match_criteria` | `tests/yaml_store_tests.rs::parses_all_match_criteria` |
| `YamlStoreTests.cs` | `A_single_monitor_becomes_a_one_element_list` | `tests/yaml_store_tests.rs::a_single_monitor_becomes_a_one_element_list` |
| `YamlStoreTests.cs` | `A_monitor_list_is_preserved_in_order` | `tests/yaml_store_tests.rs::a_monitor_list_is_preserved_in_order` |
| `YamlStoreTests.cs` | `Rules_default_to_enabled_all_and_the_global_defaults` | `tests/yaml_store_tests.rs::rules_default_to_enabled_all_and_the_global_defaults` |
| `YamlStoreTests.cs` | `A_rule_overrides_the_global_defaults` | `tests/yaml_store_tests.rs::a_rule_overrides_the_global_defaults` |
| `YamlStoreTests.cs` | `Round_trips_through_save_and_load` | `tests/yaml_store_tests.rs::round_trips_through_save_and_load` |
| `YamlStoreTests.cs` | `Round_trips_values_that_need_yaml_escaping` | `tests/yaml_store_tests.rs::round_trips_values_that_need_yaml_escaping` |
| `YamlStoreTests.cs` | `Round_trips_non_ascii_spanish_text_and_a_non_bmp_character` | `tests/yaml_store_tests.rs::round_trips_non_ascii_spanish_text_and_a_non_bmp_character` |
| `YamlStoreTests.cs` | `Invalid_yaml_throws_a_readable_error` | `tests/yaml_store_tests.rs::invalid_yaml_throws_a_readable_error` |
| `YamlStoreTests.cs` | `An_unknown_state_names_the_offending_value` | `tests/yaml_store_tests.rs::an_unknown_state_names_the_offending_value` |
| `YamlStoreTests.cs` | `RenderRule_produces_the_same_block_that_Save_would_write_for_that_rule` | `tests/yaml_store_tests.rs::render_rule_produces_the_same_block_that_save_would_write_for_that_rule` |
| `YamlStoreTests.cs` | `A_rule_without_bleed_defaults_to_auto` | `tests/yaml_store_tests.rs::a_rule_without_bleed_defaults_to_auto` |
| `YamlStoreTests.cs` | `Bleed_auto_is_the_same_as_omitting_it` | `tests/yaml_store_tests.rs::bleed_auto_is_the_same_as_omitting_it` |
| `YamlStoreTests.cs` | `Bleed_zero_is_an_explicit_override_not_auto` | `tests/yaml_store_tests.rs::bleed_zero_is_an_explicit_override_not_auto` |
| `YamlStoreTests.cs` | `An_explicit_bleed_value_is_parsed` | `tests/yaml_store_tests.rs::an_explicit_bleed_value_is_parsed` |
| `YamlStoreTests.cs` | `An_invalid_bleed_value_names_the_offending_rule_and_value` | `tests/yaml_store_tests.rs::an_invalid_bleed_value_names_the_offending_rule_and_value` |
| `YamlStoreTests.cs` | `Bleed_round_trips_through_save_and_load` | `tests/yaml_store_tests.rs::bleed_round_trips_through_save_and_load` |
| `YamlStoreTests.cs` | `Auto_bleed_is_not_written_to_the_file_at_all` | `tests/yaml_store_tests.rs::auto_bleed_is_not_written_to_the_file_at_all` |
| `YamlStoreTests.cs` | `A_rect_with_right_before_left_is_rejected` | `tests/yaml_store_tests.rs::a_rect_with_right_before_left_is_rejected` |
| `YamlStoreTests.cs` | `A_rect_with_bottom_before_top_is_rejected` | `tests/yaml_store_tests.rs::a_rect_with_bottom_before_top_is_rejected` |
| `YamlStoreTests.cs` | `An_empty_document_yields_an_empty_rule_set` | `tests/yaml_store_tests.rs::an_empty_document_yields_an_empty_rule_set` |
| `YamlStoreTests.cs` | `Update_does_not_discard_a_rule_appended_by_another_writer_in_between` | `tests/yaml_store_tests.rs::update_does_not_discard_a_rule_appended_by_another_writer_in_between` |
| `YamlStoreTests.cs` | `Save_with_a_stale_in_memory_snapshot_does_lose_a_concurrently_appended_rule` | `tests/yaml_store_tests.rs::save_with_a_stale_in_memory_snapshot_does_lose_a_concurrently_appended_rule` |
| `YamlStoreTests.cs` | `A_failed_write_leaves_the_original_file_untouched` | `tests/yaml_store_tests.rs::a_failed_write_leaves_the_original_file_untouched` |
| `YamlStoreTests.cs` | `Save_keeps_a_rolling_backup_of_the_previous_contents` | `tests/yaml_store_tests.rs::save_keeps_a_rolling_backup_of_the_previous_contents` |

Las 6 pruebas nuevas están en `tests/compatibility_tests.rs`: escalares, anclas YAML, no-op byte a byte, escritores concurrentes, validación JSON y renderizado byte a byte.

## Etapa 2: harness de paridad sin mutaciones

Desde la raíz del repositorio:

```powershell
.\rust\parity.ps1 -RulesPath .\mis-reglas.yaml -OutputDirectory "$env:TEMP\monselect-parity"
```

Ambos parámetros son opcionales. El archivo predeterminado es
`$env:APPDATA\MonSelect\rules.yaml`; el directorio de salida predeterminado es
`$env:TEMP\monselect-parity`. El script compila ambos probes en Release, ejecuta
C# y Rust consecutivamente, guarda `csharp.jsonl` y `rust.jsonl` en UTF-8 sin BOM,
muestra las líneas distintas y termina con `N ventanas, M iguales, K distintas`.
Ambos ejecutables y ambos archivos usan LF como terminador de línea.
N cuenta la unión de HWND de ambas corridas; una ventana ausente cuenta como distinta.
La comparación es ordinal, sensible a mayúsculas. No se ejecutó contra el escritorio
durante la implementación: esa comprobación queda a cargo del usuario.

Los ejecutables también aceptan `--plan [rules.yaml]`. Un archivo inexistente o
inválido produce un error por stderr y código de salida 1; nunca se crea una config.
Usan `YamlStore.Load`/`rules::load`, conservan el orden de `EnumWindows` con el filtro
de la app (visible y con título) y llaman al motor real con `force: true`.
El orden de evaluación se mantiene para `first` y `rotate`; sólo se ordena la salida,
por HWND numérico sin signo. Los calls conservan el orden de cada intento.
La cura de paths y la migración v1 se calculan en memoria como en Bootstrap;
si falta un origen, se difiere la migración completa. Si hay nombres de rect
duplicados en v1 y todos los orígenes se resuelven, el arranque falla como en la app.
No se actualizan labels: el motor no los consulta y no se exportan en el plan.

### Frontera de seguridad y auditoría

- `RecordingWindowSystem` delega las ocho lecturas de `IWindowSystem`/`WindowSystem`.
  Intercepta los cinco métodos mutantes: esquinas DWM, style, frame change, placement y show.
  Ninguna llama al objeto interno. No simula cambios: los retries siguen leyendo el
  escritorio real y pueden agotarse si el destino difiere de la ventana actual.
- Las rutas nativas de lectura de `WindowProbe` (PID, exe, command line, ticks,
  título, clase), de enumeración y de monitores sólo consultan el sistema.
  `GetVisibleBounds`/`MeasureContentInset` sólo consultan DWM, rects e hijos.
  Los setters nativos (`DwmSetWindowAttribute`, `SetWindowLongPtr`, `SetWindowPos`,
  `SetWindowPlacement`, `ShowWindow`) quedan detrás del recorder y no se invocan.
  La lectura interna de placement del setter real tampoco hace falta para registrar
  su intención: se registra showCmd y rect, en la frontera que usa el motor.
- C# compila las fuentes originales de Core dentro del probe, excluyendo únicamente
  `StyleStore.cs` y los artefactos de compilación. Su reemplazo exclusivo del probe
  carga el historial real, mantiene Remember/Forget/TryGet en memoria y hace Save
  sin operaciones de disco. Core y App originales siguen compilando sin cambios.
- Rust agrega sólo `StyleStore::read_only` a Core: carga el historial real y bloquea
  Save antes de serializar o escribir. `StyleStore::new` conserva su comportamiento.
  No se reemplazó el motor ni el placer de ninguna implementación.
- No se instancia Bootstrap ni WindowWatcher, no se ejecutan seed/Heal/Migrate/Update
  persistentes ni se conecta un sink de log a disco. Se lee `borderless.json` de la
  app para preservar la clasificación de ventanas ya administradas. Los dos delays
  inyectados no esperan; las listas de retry y sus comparaciones quedan intactas.

### Contrato JSON y límites

Orden fijo de campos: `hwnd`, `exe`, `class`, `rule`, `calls`, `skip_reason`.
HWND usa hexadecimal minúsculo sin padding. `exe` y `rule` pueden ser null.
Cada call tiene `op` y `args`; los op son `set_square_corners`, `set_style`,
`apply_frame_change`, `set_placement`, `show`. Style y show_cmd son enteros;
los rects usan left/top/right/bottom enteros, sin traducción de paths.
JSON manual sin espacios: Unicode literal salvo controles y pares sustitutos,
que usan escapes `\u` minúsculos. No hay timestamps ni mensajes localizados del motor.
`parity-fixture.jsonl` verifica el mismo resultado en ambas suites.

`skip_reason` es vacío cuando hubo aplicación/intentos; los demás valores son
`window_unavailable`, `not_application_window`, `no_match`, `first_already_seen`,
`alias_not_declared`, `monitor_missing`, `engine_error`. No expone mensajes de error
específicos de cada runtime. Los resultados Applied/Resisted se reflejan en las
decisiones y cantidad de llamadas, sin inventar un estado de ventana posterior.

No hay snapshot compartido: cambios de ventanas, foco/orden Z, procesos, monitores,
rules.yaml o borderless.json entre corridas pueden generar diferencias legítimas.
El modo no prueba que una ventana acepte una colocación ni reproduce su reacción
a una mutación. Los errores de lectura específicos del runtime se normalizan por
categoría, sin prometer igualdad de sus textos. La comparación real queda pendiente.

### Verificación sin escritorio

```powershell
dotnet restore --source "$env:USERPROFILE\.nuget\packages" -p:NuGetAudit=false
dotnet test --no-restore -- RunConfiguration.TestSessionTimeout=120000
dotnet build --no-restore
dotnet restore tools/probe/tests/Probe.Tests.csproj --source "$env:USERPROFILE\.nuget\packages" -p:NuGetAudit=false
dotnet test tools/probe/tests/Probe.Tests.csproj --no-restore -- RunConfiguration.TestSessionTimeout=120000
cd rust
cargo test --offline
cargo clippy --offline --all-targets -- -D warnings
cargo fmt --check
```

Las pruebas nuevas viven fuera de la solución para respetar el alcance autorizado
de archivos; se ejecutan explícitamente con su csproj. Cubren todas las mutaciones
del recorder, todas sus lecturas, JSON compartido, retries sin espera, preparación
de config y una ejecución del motor/placer borderless con ventanas falsas que
verifica la ausencia de cambios en el sistema interno y de archivos nuevos.
