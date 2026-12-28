"""Lo que suena en una Mac, contado a la isla. Corre allá, por ssh y sin instalar nada: la isla se lo manda entero en el pedido. Un renglón de JSON cada vez que algo cambia, y por la entrada
le llegan las órdenes: «seguir», «pausar», «otro» o «anterior», de qué programa eran y a qué hora de acá las tocó. Si nadie toca nada, sólo mira. Se va cuando se corta."""
import base64, ctypes as C, json, os, select, subprocess, sys, threading, time

P = C.c_void_p
objc, sis = C.CDLL("/usr/lib/libobjc.A.dylib"), C.CDLL("/usr/lib/libSystem.B.dylib")
C.CDLL("/System/Library/Frameworks/Foundation.framework/Foundation")
mr = C.CDLL("/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote")
for f, da, lleva in ((objc.objc_getClass, P, [C.c_char_p]), (objc.sel_registerName, P, [C.c_char_p]), (objc.object_getClassName, C.c_char_p, [P]), (objc.objc_autoreleasePoolPush, P, []), (objc.objc_autoreleasePoolPop, None, [P]),
                     (sis.dispatch_queue_create, P, [C.c_char_p, P]), (sis.proc_name, C.c_int, [C.c_int, C.c_char_p, C.c_uint]), (mr.MRMediaRemoteGetLocalOrigin, P, []), (mr.MRMediaRemoteGetNowPlayingInfo, None, [P, P]),
                     (mr.MRMediaRemoteGetNowPlayingApplicationIsPlaying, None, [P, P]), (mr.MRMediaRemoteGetNowPlayingApplicationPID, None, [P, P]), (mr.MRMediaRemoteGetSupportedCommandsForOrigin, None, [P, P, P]),
                     (mr.MRMediaRemoteCommandInfoGetCommand, C.c_int, [P]), (mr.MRMediaRemoteCommandInfoGetEnabled, C.c_bool, [P]), (mr.MRMediaRemoteSendCommand, C.c_bool, [C.c_int, P])):
    f.restype, f.argtypes = da, lleva
fila, yo = sis.dispatch_queue_create(b"isla", None), mr.MRMediaRemoteGetLocalOrigin()
ORDENES = {"seguir": (0, 2), "pausar": (1, 2), "otro": (4,), "anterior": (5,)}      # cada una, por el primero de estos mandos que tenga ese programa. El 2 es seguir y pausar en uno
ARRANQUE = "import base64,sys;exec(base64.b64decode(sys.argv[1]))"      # cómo llega: el guión va en el pedido, y así se lo repite él mismo


def dile(o, que, *a, da=P, lleva=()):
    return C.CFUNCTYPE(da, P, P, *lleva)(("objc_msgSend", objc))(o, objc.sel_registerName(que.encode()), *a)


def es(o, clase):
    return bool(o) and dile(o, "isKindOfClass:", objc.objc_getClass(clase), da=C.c_bool, lleva=(P,))      # pedirle a uno lo que no sabe hacer voltea el programa


def letras(o):
    return (dile(o, "UTF8String", da=C.c_char_p) or b"").decode("utf8", "replace") if es(o, b"NSString") else ""


def texto(s):
    return dile(objc.objc_getClass(b"NSString"), "stringWithUTF8String:", s.encode(), lleva=(C.c_char_p,))


CLAVES = {k: dile(texto("kMRMediaRemoteNowPlayingInfo" + k), "retain") for k in ("Title", "Artist", "Duration", "ElapsedTime", "Timestamp", "PlaybackRate")}


class Forma(C.Structure):
    _fields_ = [("nada", C.c_ulong), ("mide", C.c_ulong)]


class Bloque(C.Structure):
    _fields_ = [("clase", P), ("marcas", C.c_int), ("nada", C.c_int), ("hace", P), ("forma", P)]


class Pregunta:
    """Allá se pregunta con un bloque que contesta en otro hilo. Uno solo por pregunta, para siempre: no se copia ni se suelta."""

    def __init__(self, entiende, *lleva):
        self.listo, self.dice, self.debe, self.entiende = threading.Event(), None, False, entiende
        self.f, self.forma = C.CFUNCTYPE(None, P, *lleva)(self.llega), Forma(0, C.sizeof(Bloque))
        self.b = Bloque(C.addressof(P.in_dll(sis, "_NSConcreteGlobalBlock")), 1 << 28, 0, C.cast(self.f, P), C.addressof(self.forma))

    def llega(self, _, *a):
        alberca = objc.objc_autoreleasePoolPush()
        try:
            self.dice = self.entiende(*a)
        except Exception:
            self.dice = None
        objc.objc_autoreleasePoolPop(alberca)
        self.listo.set()

    def hacer(self, f, *antes):
        if self.debe and not self.listo.wait(3):
            return None      # la anterior sigue sin contestar: lo que llegue es de ésa
        self.dice, self.debe = None, True
        self.listo.clear()
        f(*antes, C.addressof(self.b))
        self.debe = not self.listo.wait(3)
        return None if self.debe else self.dice


def ficha(d):
    if not d:
        return {}
    de = lambda k: dile(d, "objectForKey:", CLAVES[k], lleva=(P,))
    cifra = lambda k: dile(de(k), "doubleValue", da=C.c_double) if es(de(k), b"NSNumber") else 0.0
    va, cuando = cifra("ElapsedTime"), dile(de("Timestamp"), "timeIntervalSince1970", da=C.c_double) if es(de("Timestamp"), b"NSDate") else 0.0
    return {"tema": letras(de("Title")).strip(), "quien": letras(de("Artist")).strip(), "dura": cifra("Duration"), "va": va, "cuando": cuando, "ritmo": cifra("PlaybackRate")}


def acepta(l):
    son = [dile(l, "objectAtIndex:", i, lleva=(C.c_ulong,)) for i in range(dile(l, "count", da=C.c_ulong))] if l else []
    return {mr.MRMediaRemoteCommandInfoGetCommand(x) for x in son if mr.MRMediaRemoteCommandInfoGetEnabled(x)}


def bytes_de(d):
    n = dile(d, "length", da=C.c_ulong) if d else 0
    return C.string_at(dile(d, "bytes"), n) if 0 < n < 4 << 20 else b""


def chica(tapa, _):
    """A 160 puntos de lado: entera pesa diez veces más, y por un Wi-Fi flojo tarda. Si no se deja achicar va como vino."""
    d = dile(tapa, "imageData") if tapa and objc.object_getClassName(tapa) == b"MRArtwork" else None
    if not d:
        return b""
    io = C.CDLL("/System/Library/Frameworks/ImageIO.framework/ImageIO")
    for f, da, lleva in ((io.CGImageSourceCreateWithData, P, [P, P]), (io.CGImageSourceCreateThumbnailAtIndex, P, [P, C.c_size_t, P]), (io.CGImageDestinationCreateWithData, P, [P, P, C.c_size_t, P]),
                         (io.CGImageDestinationAddImage, None, [P, P, P]), (io.CGImageDestinationFinalize, C.c_bool, [P])):
        f.restype, f.argtypes = da, lleva
    como, sale, cifra = dile(objc.objc_getClass(b"NSMutableDictionary"), "dictionary"), dile(objc.objc_getClass(b"NSMutableData"), "data"), objc.objc_getClass(b"NSNumber")
    for k, v in (("kCGImageSourceCreateThumbnailFromImageAlways", dile(cifra, "numberWithBool:", True, lleva=(C.c_bool,))), ("kCGImageSourceThumbnailMaxPixelSize", dile(cifra, "numberWithInt:", 160, lleva=(C.c_int,)))):
        dile(como, "setObject:forKey:", v, P.in_dll(io, k), da=None, lleva=(P, P))
    de = io.CGImageSourceCreateWithData(d, None)
    foto, a = io.CGImageSourceCreateThumbnailAtIndex(de, 0, como) if de else None, io.CGImageDestinationCreateWithData(sale, texto("public.jpeg"), 1, None)
    if foto and a:
        io.CGImageDestinationAddImage(a, foto, None)
        if io.CGImageDestinationFinalize(a):
            return bytes_de(sale)
    return bytes_de(d)


def la_tapa():
    """La pide otro proceso, que hace sólo eso: en uno donde ya se preguntó qué suena viene vacía."""
    try:
        return subprocess.run([sys.executable, "-c", ARRANQUE, sys.argv[1], "tapa"], stdin=subprocess.DEVNULL, capture_output=True, timeout=8).stdout
    except (OSError, subprocess.SubprocessError, IndexError):
        return b""


if sys.argv[2:] == ["tapa"]:
    if objc.objc_getClass(b"MRNowPlayingRequest"):
        pedido = dile(dile(objc.objc_getClass(b"MRNowPlayingRequest"), "alloc"), "initWithOrigin:", yo, lleva=(P,))
        tapa = Pregunta(chica, P, P)
        sys.stdout.buffer.write(tapa.hacer(lambda p: dile(pedido, "requestNowPlayingItemArtworkOnQueue:completion:", fila, p, da=None, lleva=(P, P))) or b"")
        sys.stdout.flush()
    os._exit(0)
que, suena, quien, puede = Pregunta(ficha, P), Pregunta(bool, C.c_bool), Pregunta(int, C.c_int), Pregunta(acepta, P)


def programa():
    n = quien.hacer(mr.MRMediaRemoteGetNowPlayingApplicationPID, fila)
    b = C.create_string_buffer(256)
    return b.value.decode("utf8", "replace") if n and sis.proc_name(n, b, 256) > 0 else ""


def sonando():
    return suena.hacer(mr.MRMediaRemoteGetNowPlayingApplicationIsPlaying, fila)      # None es que no se sabe


def mandos():
    hay = puede.hacer(mr.MRMediaRemoteGetSupportedCommandsForOrigin, yo, fila) or ()
    return {k: next((x for x in son if x in hay), None) for k, son in ORDENES.items()}


def mirar():
    d, app = que.hacer(mr.MRMediaRemoteGetNowPlayingInfo, fila), programa()
    if not d or not app or not d["tema"]:
        return {}
    hay, si = mandos(), bool(sonando())
    pasó = max(0.0, time.time() - d["cuando"]) * (d["ritmo"] or 1.0) if si and d["cuando"] else 0.0
    va = d["va"] + pasó
    return {"app": app, "tema": d["tema"], "quien": d["quien"], "suena": si, "va": round(min(va, d["dura"]) if d["dura"] > 0 else va, 1), "dura": round(d["dura"], 1), "seguir": hay["pausar" if si else "seguir"] is not None, "otro": hay["otro"] is not None, "anterior": hay["anterior"] is not None}


def decir(d):
    van = (json.dumps({**d, "reloj": time.time()}) + "\n").encode()
    try:
        while van:
            van = van[os.write(1, van):]
    except OSError:
        os._exit(0)


def obedecer(renglon):
    d = json.loads(renglon)
    orden, tarda = d.get("orden"), time.time() - float(d.get("cuando") or 0)
    # Llegó a tiempo, lo que uno tocó sigue siendo lo que suena, y no está ya como uno quería.
    if orden in ORDENES and tarda < 5 and programa() == d.get("app") and (orden in ("otro", "anterior") or sonando() is (orden == "pausar")):
        cual = mandos()[orden]
        if cual is not None:
            mr.MRMediaRemoteSendCommand(cual, None)


def firma(d):
    return {k: x for k, x in d.items() if k not in ("va", "tapa")}


# La tapa que da puede ser todavía la del tema anterior: se la pide unas veces más, y se cuenta si es otra.
antes, contado, vieja, pide, resto, oyo, contesta = None, time.time(), b"", 0, b"", time.time(), False
while True:
    alberca = objc.objc_autoreleasePoolPush()
    d = mirar()
    contesta, antes = contesta or antes is None, antes or {}
    otro = (d.get("app"), d.get("tema"), d.get("quien")) != (antes.get("app"), antes.get("tema"), antes.get("quien"))
    pide = 4 if otro else pide
    if d and pide:
        pide -= 1
        b = la_tapa()
        if b and (b != vieja or otro):
            pide, vieja = pide if b == vieja else 0, b
            if len(b) < 400000:
                d["tapa"] = base64.b64encode(b).decode()
    ya = time.time()
    corrido = abs(d.get("va", 0) - antes.get("va", 0) - (ya - contado if d.get("suena") else 0)) > 2      # lo adelantó o lo atrasó
    if contesta or firma(d) != firma(antes) or d.get("tapa") or d and corrido:
        decir(d)
        antes, contado, contesta = d, ya, False
    objc.objc_autoreleasePoolPop(alberca)
    if ya - oyo > 200:
        os._exit(0)      # la isla habla cada minuto: del otro lado ya no hay nadie
    if select.select([0], [], [], 1.5)[0]:
        b = os.read(0, 65536)
        if not b:
            os._exit(0)
        oyo, resto, contesta = time.time(), resto + b, True
        *son, resto = resto.split(b"\n")
        for r in filter(None, son):
            try:
                obedecer(r)
            except Exception:
                pass
        time.sleep(0.25)      # que el programa haga caso
