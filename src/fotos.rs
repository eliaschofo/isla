//! Las fotos: cada estado de la isla en un archivo, con lo que hay en la PC en ese momento y sin mostrar nada en la pantalla.
//! Con esto se mira un cambio antes de ponerlo: `isla --foto carpeta [parte del nombre | busca:lo que se escriba en la lupa]`.
use crate::ajustes::*;
use crate::barra::*;
use crate::*;

type Caso = (&'static str, fn(&mut Isla));
const CASOS: &[Caso] = &[
    ("1-cerrada", |_| {}),
    ("2-avisos", |i| i.ensayar_avisos("avisos")),
    ("2-codigos", |i| i.ensayar_avisos("codigos")),
    ("3-en-curso", |i| i.ensayar_avisos("en-curso")),
    ("3-abriendo", |i| i.ensayar_avisos("abriendo")),
    ("3-auriculares", |i| i.ensayar_avisos("auriculares")),
    ("4-abierta", |i| {
        i.b.abierta = true;
        i.ensayar_avisos("abierta");
    }),
    ("4-musica-nada", |i| {
        i.b.abierta = true;
        i.discos = vec![Arc::new(musica::sin_abrir())];
    }),
    ("4-musica-cerrado", |i| {
        i.b.abierta = true;
        i.discos = vec![];
    }),
    ("4-musica-colgada", |i| {
        i.b.abierta = true;
        i.discos = musica::de_muestra();
        i.ensayar_colgada(true, 1);
    }),
    ("4-musica-viene", |i| {
        i.b.abierta = true;
        i.discos = musica::de_muestra();
        i.ensayar_colgada(true, 0);
    }),
    ("4-musica-otras", |i| {
        i.b.abierta = true;
        (i.discos, i.b.arriba, i.b.escucha) = (musica::de_muestra(), Arriba::Musica, Some((0, 0)));
    }),
    ("4-musica-del-celular", |i| {
        i.b.abierta = true;
        i.discos = musica::de_muestra();
        i.discos.rotate_left(1);
        i.discos.push(Arc::new(musica::sin_abrir()));
        (i.b.arriba, i.b.escucha) = (Arriba::Musica, Some((0, 0)));
    }),
    ("5-menu", |i| {
        i.b.abierta = true;
        if let Some(a) = i.ventanas.apps.iter().find(|a| !a.ventanas.is_empty()) {
            (i.b.arriba, i.b.sobre) = (Arriba::Menu(Some(a.id)), Some(Sobre::Boton(Que::App(a.id))));
        }
    }),
    ("4-en-la-mano", |i| i.ensayar_arrastre(false)),
    ("4-traen-algo", |i| i.ensayar_arrastre(true)),
    ("5-ventanas", |i| {
        i.b.abierta = true;
        if let Some(a) = i.ventanas.apps.iter().max_by_key(|a| a.ventanas.len()) {
            (i.b.arriba, i.b.sobre) = (Arriba::Ventanas(a.id), Some(Sobre::Boton(Que::App(a.id))));
            i.encima = Some((BARRA, Que::App(a.id)));
        }
    }),
    ("6-hora", |i| hora(i, "")),
    ("7-hora-encima", |i| hora(i, "encima")),
    ("7-hora-reservas", |i| hora(i, "reservas")),
    ("7-hora-reservas-encima", |i| hora(i, "reservas-encima")),
    ("7-hora-tocado", |i| hora(i, "tocado")),
    ("7-hora-nada", |i| hora(i, "nada")),
    ("7-hora-anotando", |i| hora(i, "anotando")),
    ("7-hora-corrigiendo", |i| hora(i, "corrigiendo")),
    ("7-hora-borrando", |i| hora(i, "borrando")),
    ("7-hora-serie-borrando", |i| hora(i, "serie-borrando")),
    ("8-tiras", |i| {
        i.b.abierta = true;
        i.levantar(Panel::Tiras, Sobre::Islita("mandos"));
        i.apretado = Some(Apretado { v: BARRA, que: Que::Tira(Mando::Volumen), m: Marco::default(), de: (0., 0.) });
    }),
    ("8-redes", |i| levantar(i, Mando::Wifi)),
    ("8-aparatos", |i| levantar(i, Mando::Bluetooth)),
    ("9-sin-nvidia", |i| {
        i.b.abierta = true;
        i.medidas.sin_nvidia = true;
    }),
    ("a-procesos", |i| {
        i.b.abierta = true;
        i.ver_procesos(true);
    }),
    ("b-partes", |i| {
        i.b.abierta = true;
        i.ver_procesos(true);
        i.ensayar_procesos(false);
    }),
    ("c-terminar", |i| {
        i.b.abierta = true;
        i.ver_procesos(true);
        i.ensayar_procesos(true);
    }),
    ("9-apagar", |i| {
        i.b.abierta = true;
        i.levantar(Panel::Energia, Sobre::Boton(Que::Reloj));
    }),
    ("9-apagar-duda", |i| {
        i.b.abierta = true;
        i.levantar(Panel::Energia, Sobre::Boton(Que::Reloj));
        i.a.duda = Some((Energia::Apagar, 0, 3));
    }),
    ("che-llama", |i| i.ensayar_che("llama")),
    ("che-piensa", |i| i.ensayar_che("piensa")),
    ("che-contesta", |i| i.ensayar_che("contesta")),
    ("che-charla", |i| i.ensayar_che("charla")),
    ("che-encima", |i| i.ensayar_che("encima")),
    ("che-corrida", |i| i.ensayar_che("corrida")),
    ("che-corrida-apenas", |i| i.ensayar_che("corrida-apenas")),
    ("che-corrida-arriba", |i| i.ensayar_che("corrida-arriba")),
    ("che-corrida-fotos", |i| i.ensayar_che("corrida, con fotos")),
    ("che-escribe", |i| i.ensayar_che("escribe")),
    ("che-entera", |i| i.ensayar_che("entera")),
    ("avisos-se-lo-lleva", |i| i.ensayar_avisos("se-lo-lleva")),
    ("che-foto", |i| i.ensayar_che("foto")),
    ("che-fotos", |i| i.ensayar_che("fotos")),
    ("che-enteras-fotos", |i| i.ensayar_che("entera, con fotos")),
    ("che-grande", |i| i.ensayar_che("grande")),
    ("che-esquina", |i| i.ensayar_che("esquina")),
    ("lupa-vacia", |i| i.ensayar_lupa("", None)),
    ("muestra-lupa", |i| {
        // Las carpetas y los archivos salen de la carpeta `muestra`; las apps, de `datos/inicio.txt`. Así no se ve nada de esta PC.
        let hay = catalogo::de_adentro(&raiz().join("muestra").to_string_lossy()).unwrap_or_default();
        (i.l.catalogo.carpetas, i.l.catalogo.recientes) = hay.into_iter().partition(|h| h.carpeta);
        i.l.catalogo.recientes.iter_mut().for_each(|h| h.que = catalogo::sintetico(&h.renglon)); // como se ve ahí lo último que se usó
        i.pintar_inicio(); // antes de mostrarla: a la vista no cambia nada de lugar
        i.ensayar_lupa("", Some((0, 2, false)));
    }),
    ("muestra-barra", |i| {
        i.b.abierta = true;
        (i.medidas.cpu, i.medidas.placa) = (Some(23), Some(9));
        i.discos = musica::de_muestra();
        i.ensayar_avisos("muestra");
        i.h.ensayar("tocado");
        i.levantar(Panel::Tiras, Sobre::Islita("mandos"));
        i.apretado = Some(Apretado { v: BARRA, que: Que::Tira(Mando::Volumen), m: Marco::default(), de: (0., 0.) });
    }),
    ("lupa-carpeta", |i| i.ensayar_lupa("carpeta:Descargas", None)),
    ("lupa-nombre", |i| i.ensayar_lupa("", Some((0, 7, false)))),
    ("lupa-opciones", |i| i.ensayar_lupa("", Some((0, 12, true)))),
    ("lupa-renglon", |i| i.ensayar_lupa("", Some((2, 2, false)))),
];
fn hora(i: &mut Isla, caso: &str) {
    i.encima = i.h.ensayar(caso).map(|q| (RINCON, q));
}
fn levantar(i: &mut Isla, m: Mando) {
    i.b.abierta = true;
    i.tocar_mando(m);
}

pub fn sacar(carpeta: &str, filtro: &str) {
    _ = std::fs::create_dir_all(carpeta);
    con(|i| {
        i.placa.quieta.set(true);
        i.juntar();
        i.b.adelante = sistema::adelante().0 as isize;
    });
    medidas::mirar(true);
    esperar(5000);
    let busca = filtro.strip_prefix("busca:");
    if let Some(t) = busca {
        con(|i| i.ensayar_lupa(t, None));
        esperar(3000);
        esperar_dibujos();
        return retratar(&format!("{carpeta}\\lupa, {}.png", t.replace(|c: char| !c.is_alphanumeric(), " ")));
    }
    for (nombre, f) in CASOS.iter().filter(|c| c.0.contains(filtro)) {
        let era = con(|i| {
            let era = i.discos.clone();
            f(i);
            i.ensuciar(BARRA);
            i.ensuciar(RINCON);
            era
        });
        esperar(if nombre.starts_with("8-") || nombre.contains("lupa") { 2500 } else { 300 });
        esperar_dibujos();
        retratar(&format!("{carpeta}\\{nombre}.png"));
        con(|i| {
            i.ver_procesos(false);
            i.ensayar_colgada(false, 0);
            i.cerrar_lupa(false);
            (i.h, i.q, i.e, i.d) = Default::default();
            [RINCON, CHE, ESQUINA, FOTO].into_iter().for_each(|v| i.ensuciar(v));
            (i.b.abierta, i.b.arriba, i.b.sobre, i.b.escucha, i.encima, i.apretado, i.a.duda, i.discos) = (false, Arriba::Nada, None, None, None, None, None, era.unwrap_or_default());
            i.ensuciar(BARRA);
        });
    }
}

pub fn retratar(donde: &str) {
    con(|i| {
        let (w, h) = pantalla();
        let r = i.placa.retratar(w as u32, h as u32, |dc| i.vistas.iter().for_each(|v| v.retratar(&i.placa, dc)));
        if let Err(e) = r.and_then(|px| imagen::guardar_png(donde, w as u32, h as u32, &px)) {
            anotar(format!("{donde}: {e}"));
        }
    });
}

/// Hasta que llegue el último dibujo que pidió la lupa: con la PC ocupada tardan.
fn esperar_dibujos() {
    let hasta = ahora() + 20_000;
    while ahora() < hasta && con(|i| i.l.faltan_dibujos()) == Some(true) {
        esperar(200);
    }
}

/// Deja pasar ese rato atendiendo lo que llega.
pub fn esperar(ms: u64) {
    let hasta = ahora() + ms;
    vaciar();
    while ahora() < hasta {
        let mut m = MSG::default();
        while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe {
                _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        unsafe { Sleep(10) };
    }
    vaciar();
}
