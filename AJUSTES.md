# Ajustes

La isla anda sin configurar nada. Lo que quieras sumar va en un `config.json` al lado del programa, en `%LOCALAPPDATA%\Isla` si la instalaste. Hay uno corto para empezar en [config.ejemplo.json](config.ejemplo.json). Se lee al prenderla: después de cambiarlo, cerrala con `isla.exe --salir`, que la tarea la vuelve a prender en menos de un minuto.

Donde dice **programa** va una lista con el ejecutable y lo que lleva: `["C:/ruta/pythonw.exe", "-I", "C:/ruta/agenda.py"]`. Corre sin ventana, con la carpeta de la isla como carpeta de trabajo.

## Lo de todos los días

| Clave | Qué hace |
|---|---|
| `atajos` | Con qué se abren y se cierran, además de la tecla de Windows: `{ "lupa": "S", "che": "Alt+C" }`. Puede llevar `Alt`, `Ctrl` y `Mayús` |
| `clima.latitud`, `clima.longitud` | La temperatura de afuera, de Open-Meteo |
| `musica.programas` | Sólo estos programas cuentan, por una parte de su nombre: `["Spotify"]`. Sin esto, cualquiera menos los de chat. Las páginas entran igual, si dicen qué tema es y de quién y no dura menos de un minuto |
| `musica.siempre` | El id de tu reproductor en Windows (lo da `Get-StartApps`). Abierto está en la pastilla y no en la fila. Cerrado es un ícono más, y tocarlo lo abre |
| `musica.colgar` | `{ "ancho": 384, "alto": 700, "costado": 8, "arriba": 30 }`. Al tocar la pastilla, la ventana del reproductor cuelga de la barra con ese tamaño. `costado` es el borde invisible de la ventana y `arriba` la tira de sus botones, que no se ve |
| `archivos.donde` | Las carpetas donde busca la lupa. Sin esto, Escritorio, Descargas, Documentos, Imágenes, Videos, Música y OneDrive |
| `archivos.fuera` | Nombres de carpetas que no mira |
| `sin_mostrar` | Nombres de carpetas cuyos archivos no aparecen en lo último que usaste |
| `discos_que_duermen` | Discos en los que no abre los archivos para mostrar una miniatura: `["F:"]` |
| `de_la_casa` | Programas que pueden ocupar toda la pantalla sin que la barra deje de subir: `["fondo.exe"]` |
| `escritorios` | Clases de ventana que cuentan como el escritorio, para quien usa un programa de fondo |

Windows ya usa casi todas las letras, y cada combinación es del primero que la pide. Al entrar a Windows la isla prende antes que el Explorador y se queda con las de `atajos`. Hay algunas que no suelta nunca, como la C sola: a ésas sumales `Alt`. Para tenerlas ahora mismo reinicialo con la isla prendida, que vuelve solo:

```powershell
Stop-Process -Name explorer
```

## Música de otra compu

`musica.otras` suma lo que suena en otras: `[{ "nombre": "la Mac", "ssh": "mac" }]`. Va en la misma pastilla. Si suena en más de un lado, con el mouse encima suben los demás, cada uno con sus botones.

| Clave | Qué es |
|---|---|
| `nombre` | Cómo la nombra: «Pausa en la Mac» |
| `ssh` | Con qué nombre entrás a esa Mac por SSH, sin que pida clave. No le instala nada. Hace falta su `python3`, que viene con las herramientas de Xcode. Probado en macOS 12 |
| `corre` | En vez de `ssh`, un **programa** tuyo para cualquier otra. Con cada cambio escribe un renglón como el que recibe `/suena`, y lee las órdenes: `{ "orden": "seguir", "app": "…" }`, `pausar`, `otro` o `anterior`. Si cada renglón lleva en `reloj` la hora de allá, la orden vuelve con `cuando`, en esa misma hora, para no cumplir una vieja. Cuando se le cierra la entrada tiene que terminar |
| `dibujo` | Opcional. Otro símbolo de Segoe Fluent Icons para esa compu |

## Pedirte algo

Un programa tuyo puede dejarte un aviso en la esquina. Escribe `avisos/ID.json` en la carpeta de la isla:

```json
{ "texto": "Entrá a tu cuenta", "quien": "Copia diaria", "tipo": "pagina", "destino": "https://example.org", "creado": "2027-01-04T10:30:00" }
```

| `tipo` | Al tocarlo |
|---|---|
| `tocar` | Nada más: alcanza con que lo toques |
| `abrir` | Abre `destino`, que puede ser un programa, un archivo o una carpeta |
| `pagina` | Abre `destino`, que es una dirección web, en su propia ventana. El aviso sigue hasta que la cierres o digas que ya está |

La isla contesta en `avisos/ID.fin`. Con `tocar` y `abrir` dice `listo` apenas lo tocás. Con `pagina` dice primero `tocado`, y `listo` cuando terminás. Si lo sacás corriéndolo a la derecha, `sacado`. Para retirar un aviso, borrá su `.json`.

En `paginas` va el navegador con que se abren, que tiene que ser de los de Chromium: `["C:/Program Files/Google/Chrome/Application/chrome.exe", "--profile-directory=Default"]`. Sin eso usa el de siempre, y como ahí no puede saber cuándo la cerraste, espera a que toques «Listo».

## Calendario

`agenda.traer` es un programa que junta tus calendarios. La isla lo corre al prenderse, cada media hora y cuando anotás algo. Con el calendario a la vista, cada cinco minutos. Si algo de lo anotado no llegó, cada uno. Lee y escribe en `datos`:

- `calendarios.json`, los calendarios: `[{ "nombre": "Personal", "dice": "Mío", "color": "#7DA7FF", "anota": true }]`. En los que tienen `anota` se puede escribir. `dice` es el nombre corto de su botón.
- `agenda.json`, las citas: `{ "citas": [{ "id": "a1", "de": "Personal", "color": "#7DA7FF", "que": "Danza", "desde": "2027-01-05T19:30:00", "hasta": "2027-01-05T21:00:00" }] }`. Puede llevar `entero`, `donde` (el lugar), `lugar` (el lugar con su dirección), `detalle`, `abrir` (una dirección web) y `serie` (de cuál es, si se repite). Una con `son`, como `[{ "hora": "20:30", "personas": 4 }]`, se muestra como reservas. Sin `id`, no se puede corregir desde la isla.
- `por-subir/*.json`, lo que hiciste en la isla y todavía no llegó a tu calendario. El nombre empieza con la hora. Llevá cada uno a su calendario y borralo. `hacer` es `anotar`, `cambiar`, `mover` (de `sale` a `en`; `era` es el id anterior), `borrar` o `cortar` (ésa y las que siguen). Si se repite, `repite` lleva la regla: `FREQ=WEEKLY;BYDAY=TU,TH`.

`agenda.limpiar` es opcional: un programa que mejora lo que escribiste antes de subirlo. Encuentra el texto en `por-limpiar/HORA~ID.json`, corrige el de `por-subir` y borra el primero. Tiene un minuto.

## Códigos de ingreso

Muestra en la esquina los que te hacen falta en la PC, y se copian al tocarlos. Llegan por la puerta local o de estos lugares:

- `codigos.correos`: nombres de credenciales de Windows. Cada una guarda `https://direccion#clave`. La isla le manda `{ "clave": "…", "vistos": […] }` y espera `{ "ids": […], "mails": [{ "texto": "…", "de": "…", "cuando": 1767225600000 }] }`. Pregunta cada cinco segundos mientras estás usando la PC, y no con algo a pantalla completa.
- `codigos.lista` y `codigos.uno`: programas para un gestor de contraseñas. El primero deja en `datos/con-codigo.json` qué cuentas tienen código, `[{ "id": "…", "boveda": "…", "sitio": "github", "dominio": "github.com", "otros": [] }]`. El segundo recibe `id` y `boveda`, y manda la semilla por la puerta local: `{ "id": "…", "semilla": "otpauth://…" }`.
- `codigos.puerto`: el de la puerta local, 4796 si no decís otro.

Un agente que maneja un navegador con Playwright puede poner un código en una página sin leerlo, con [codigo.js](codigo.js), que explica arriba cómo se usa. Los que reconoce como de un banco o de un pago no los da. De qué sitio es cada uno sale de [marcas.txt](origenes/marcas.txt). Si el ícono que da Google no sirve, dejá el tuyo al lado, con el nombre del dominio: `origenes/github.com.png`.

## La puerta local

`http://127.0.0.1:4796`, escrita así: con `localhost` no anda. Pide el encabezado `X-Isla`, con cualquier valor, y rechaza lo que traiga `Origin`, así una página no puede usarla. No pide clave: cualquier programa de esta PC puede, también para esperar un código.

| Pedido | Qué hace |
|---|---|
| `POST /llego` | Un mensaje que puede traer un código: `{ "texto": "…", "de": "GitHub", "app": "com.google.android.apps.messaging" }` |
| `POST /suena` | Lo que suena en el celular: `{ "app": "…", "tema": "…", "quien": "…", "suena": true, "va": 12, "dura": 200, "cuando": 1767225600, "tapa": "base64" }`. Con `app` vacío, ya no suena nada. Un botón que ahí no anda se saca con `"anterior": false`, `otro` o `seguir` |
| `POST /musica` | `{ "orden": "seguir" }`. También `pausar`, `otro`, `anterior` o `contar`, que devuelve lo que suena |
| `POST /che` | Abre a Che con el micrófono prendido, o trae la charla si estaba en la esquina. Si le habías dejado algo escrito sin mandar, el micrófono queda apagado. Con la sesión bloqueada no abre |
| `GET /espero?sitio=` y `GET /para?sitio=` | Avisa que un código es para vos, y lo espera hasta 45 segundos |
| `GET /codigo.js` | El [codigo.js](codigo.js) de tu carpeta, con tu puerto |

## Celular

Muestra la pantalla de un Android en la barra y la maneja con el mouse y el teclado, con la del teléfono apagada. Hace falta la depuración USB, [Platform Tools](https://developer.android.com/tools/releases/platform-tools) y `scrcpy-server-v5.1`, de los [lanzamientos de scrcpy](https://github.com/Genymobile/scrcpy/releases/tag/v5.1).

| Clave | Qué es |
|---|---|
| `celular.adb` | Dónde está `adb.exe` |
| `celular.servidor` | Dónde está el servidor de scrcpy. Tiene que ser el 5.1 |
| `celular.buscar` | Opcional. Un programa que imprime la dirección de tu teléfono si no está conectado |
| `celular.extra` | Opcional. Más opciones para el servidor |
| `celular.musica` | Opcional. A qué dirección se le mandan los botones cuando la música suena en el teléfono |

## Che

Con el servicio de [Che](https://github.com/eliaschofo/che) corriendo en esta PC, aparece su botón y se le habla o se le escribe desde la barra. Usa las mismas credenciales, y la de ElevenLabs para pasar a texto lo que decís.

| Clave | Qué es |
|---|---|
| `che.cable` | El puerto del servicio, 4987 en su configuración de ejemplo |
| `che.llaves` | Con qué empiezan los nombres de sus credenciales: `"Che local / "` |
| `che.cabeza` | Dónde está `claude.exe`. Sin esto lo busca en el `PATH`. Corre sin pedirte permiso, y lo único que puede usar es la búsqueda en la web y las herramientas que le dé el servicio |
| `che.modelo`, `che.fuerza` | El modelo y su esfuerzo |
| `che.ritmo` | Qué tan rápido habla. 1 es como viene la voz |
| `che.nombre.redes` | La carpeta con `che.bin` y `voz.bin`, para que se abra diciendo «che». No vienen, porque salieron de sonidos que no se pueden redistribuir. Si entrenás las tuyas, el formato es el del [léeme de Che](https://github.com/eliaschofo/che#readme) y lo que miran está en [nombre.rs](src/nombre.rs): el mismo dibujo que en el teléfono, pero sin los graves, que en una notebook son del ventilador. Por eso las del teléfono acá oyen mal |
| `che.nombre.celular` | Opcional. La dirección del servicio de Che, para que el teléfono se calle cuando ya contestó la PC y para traer los «che» que fue aprendiendo |

Para oír su nombre tiene que conocerte: `datos/nombre/nombre` lleva los dibujos de los diez «che» que le dijiste al teléfono. Oye mientras estás usando la PC y no manda nada de lo que oye. De los últimos veinte «che» que reconoció guarda el dibujo, en `datos/nombre/de-aca`, para conocerte mejor. Nunca abre el micrófono de un auricular Bluetooth. Se apaga con el botón derecho, en el botón de Che.

## Para quien trabaja con agentes

| Clave | Qué hace |
|---|---|
| `t3` | `true` suma los hilos de [T3 Code](https://github.com/pingdotgg/t3code) a la lupa, y avisa cuando uno espera algo. Si no usás la carpeta de siempre, poné cuál es |
| `chrome_de_agentes` | `true` cuida la ventana de Chrome que compartís con tus agentes. Dejala fuera de la pantalla, con el borde izquierdo en -6000. La isla no le pone botón, te devuelve el foco si te lo saca y se lleva con ella los diálogos que abra. Un aviso con `tipo` `pestana` y parte de un título en `destino` te trae esa pestaña |
| `terminales_de_agentes` | Los programas que abren consolas solos: `["claude.exe", "codex.exe"]`. Las suyas no saltan a la cara, ni las que quedaron sin el programa que las abrió. Las que abrís vos, sí. Qué se escondió queda en `datos/terminales.tsv` |
| `iconos` | Un programa que arma `iconos.png`, una tira de cuadrados, e `iconos.txt`, con el id y el nombre de cada uno. Son los dibujos de tus proyectos |
| `cartas` | `{ "direccion": "http://127.0.0.1:4000/", "nombre": "…", "icono": "…", "abre": ["…"] }`. Otro programa tuyo donde quedan cosas para decidir. Le pide `api/aviso` y muestra lo que venga en `texto` hasta que llegue vacío. `abre` es el programa con que se abre. Sin eso, va a la dirección |
