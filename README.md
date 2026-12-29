A floating taskbar for Windows 11, drawn by the GPU. Rust, Direct2D, DirectWrite and DirectComposition.<br>
One executable, with no frameworks, no web view and no .NET. It draws nothing while it sits idle.<br>
The interface is in Spanish.

# Isla

![La barra levantada en el escritorio: el calendario, la música, las apps, la hora, el volumen y los avisos](docs/barra.webp)

Una barra para Windows 11 hecha de islitas sueltas. No se ve nada hasta que llevás el mouse al borde de abajo, y se guarda cuando lo sacás. Toma el lugar de la de Windows, que queda escondida. Si la necesitás, está en el botón derecho.

- **Apps.** La primera vez toma los programas que tenías fijos en la barra de Windows. Los de la Tienda hay que volver a fijarlos. Se acomodan arrastrándolos, y los que dejes antes de la raya quedan fijos. También se fija lo que traigas de una carpeta, de la lupa o del navegador. Si arrastrás un archivo hasta abajo, la barra sube para que lo sueltes en una app o en una carpeta.
- **Lupa.** Apps, ventanas, archivos y la web en un solo renglón. Sin escribir nada muestra tus apps, tus carpetas y lo último que usaste. Las apps se acomodan arrastrándolas y una carpeta se abre ahí mismo.
- **Calendario.** El mes y, con tu calendario conectado, lo que viene. Ahí mismo se anota como se dice: «danza los martes y jueves 19:30 a 21».
- **Lo que suena.** La tapa, el tema y por dónde va, de un programa o de una página. Con el mouse encima suben los otros lados donde hay música, también en pausa.
- **Mandos.** Wi-Fi, Bluetooth, volumen, brillo y luz nocturna. La hora, para apagar.
- **Procesos.** Lo que está abierto, junto por programa, del que más memoria usa al que menos. Desde ahí se cierra o se termina. Cuánto trabaja la placa de video se ve sólo si es NVIDIA.
- **Avisos.** Lo último que las apps dejaron en Windows, y lo que te quiera pedir un programa tuyo. Cuando un auricular sin cable ya puede sonar, lo dice un momento y se va.

![La lupa abierta, con las apps, las carpetas y lo último que se usó](docs/lupa.webp)

Las fotos llevan datos inventados, con el calendario y la temperatura ya conectados.

Con un `config.json` además muestra tu calendario, la temperatura de afuera, los códigos de ingreso que te llegan, la música y la pantalla del celular, lo que suena en otra compu y [Che](https://github.com/eliaschofo/che), un asistente de voz. Para el calendario, los códigos y la música del celular hace falta un programa tuyo que se los pase. Está todo en [AJUSTES.md](AJUSTES.md). Lo que no pongas ahí no aparece.

## Instalar

Pide Windows 11 de 64 bits. Con más de una pantalla, vive en la principal, y en las otras queda la barra de Windows. Bajá el zip de [Releases](https://github.com/eliaschofo/isla/releases/latest), descomprimilo y abrí PowerShell en esa carpeta:

```powershell
powershell -ExecutionPolicy Bypass -File .\instalar.ps1
```

Copia el programa a `%LOCALAPPDATA%\Isla`, lo prende y deja una tarea programada, «Isla», que lo abre al entrar a Windows y lo vuelve a prender si se cae. No pide permisos de administrador. El programa no está firmado: con el Control inteligente de aplicaciones prendido, Windows no lo deja abrir.

Para compilarla vos hacen falta Rust 1.101 con MSVC y las herramientas de C++ de Visual Studio. El instalador usa lo que hayas compilado:

```powershell
git clone https://github.com/eliaschofo/isla
cd isla
cargo build --release --locked
powershell -ExecutionPolicy Bypass -File .\instalar.ps1
```

## Sacarla

```powershell
powershell -ExecutionPolicy Bypass -File "$env:LOCALAPPDATA\Isla\instalar.ps1" -Sacar
```

Vuelve la barra de Windows y se borran la tarea y el programa. Tus ajustes y tus datos quedan en `%LOCALAPPDATA%\Isla`. Si no los querés más, borrá esa carpeta.

Si alguna vez te quedás sin ninguna de las dos barras, apretá Windows + R y escribí `%LOCALAPPDATA%\Isla\isla.exe --salir`. Vuelve la de Windows, y en menos de un minuto la tarea prende la isla otra vez. Para que siga apagada sin sacarla, deshabilitá la tarea «Isla» en el Programador de tareas.

## Cómo está hecha

Direct2D y DirectWrite dibujan cada pieza una vez, en una superficie de DirectComposition. Moverla, fundirla y desplazarla es trabajo del compositor de Windows, sin dibujarla de nuevo. Todo lo que se mueve va con resortes que parten de la velocidad que traían y se pueden torcer a mitad de camino. Si en Windows apagaste las animaciones, nada se mueve.

Cada parte cuenta en un [lienzo](src/lienzo.rs) cómo se ve. [La ventana](src/vista.rs) compara eso con lo que había y toca sólo lo que cambió. De la misma lista salen el mouse, el teclado y [UI Automation](src/accesible.rs), así que un lector de pantalla encuentra los mismos botones. Quieta usa entre 0,3 y 0,5 % de un núcleo y unos 120 MB en la PC donde se hizo. Corre con prioridad alta, para contestar igual con la PC llena.

Cosas que costaron y están explicadas en el código:

- Una ventana de DirectComposition se queda con los clics aunque ahí no haya nada dibujado. Con una región los deja pasar, pero la región también recorta lo que dibuja el compositor ([vista.rs](src/vista.rs)).
- La placa se cae al desbloquear la sesión, y hay que tomarla de nuevo sin que se note ([main.rs](src/main.rs)).
- Con la PC llena, Windows manda la memoria de la barra al disco y la primera vez tarda en subir. Se la clava después de usarla ([sistema.rs](src/sistema.rs)).
- La barra de Windows sigue viva atrás. Si la isla se cae o deja de contestar un minuto, vuelve sola ([ventanas.rs](src/ventanas.rs), [main.rs](src/main.rs)).

El código y los comentarios están en español. La primera línea de cada archivo dice qué hace.

## Qué sale de tu PC

Sin `config.json` y sin un programa tuyo que le hable, nada. La búsqueda en la web abre Google en tu navegador cuando la elegís. Lo demás sale sólo si lo conectás:

- **La temperatura** le manda a [Open-Meteo](https://open-meteo.com) tu ubicación con un decimal.
- **Un código de ingreso** hace que le pida a Google el ícono del sitio que lo mandó, la primera vez.
- **Che** manda lo que hablás a ElevenLabs para pasarlo a texto, junto con los nombres que tu servicio quiera que escriba bien. Apenas se abre le pasa a Claude lo que ese servicio tenga a mano y lo que hablaron antes, así contesta sin demora. Claude puede buscar en la web sin preguntarte.
- **Abrirlo diciendo «che»** se resuelve en tu PC. Hasta que lo decís no sale nada de lo que oye. Ahí empieza la charla, desde esa misma palabra.

No hay estadísticas ni cuentas.

Para mostrar lo tuyo lee de Windows tus notificaciones, qué programas abrís más y lo último que usaste. En su carpeta `datos` guarda los nombres de tus archivos, para encontrarlos al instante, tus citas, un registro de lo que le pasó, lo que le dejaste escrito a Che sin mandar, su próximo saludo y la charla hasta que su servicio la recibe. En el registro no va lo que escribís ni lo que copiás. Los códigos viven unos minutos en memoria.

Abre una puerta en `127.0.0.1:4796` para tus programas. Rechaza lo que venga de una página, pero no distingue un programa de otro.

## Probar un cambio

```powershell
cargo test
$env:ISLA_RAIZ = "$PWD\prueba"
cargo run --release -- --foto fotos
```

`ISLA_RAIZ` es otra carpeta de ajustes y datos: con eso, una isla de prueba no se cruza con la que tenés en uso. `--foto` guarda cada estado en un PNG sin mostrar nada en la pantalla. Agregale parte de un nombre, como `lupa` o `hora`, para sacar sólo ésas. Las de los códigos le piden a Google los íconos del ejemplo.

## Licencia

[MIT](LICENSE). Lo que es de otros está en [TERCEROS.md](TERCEROS.md).
