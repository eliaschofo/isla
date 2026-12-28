// El código de ingreso que mandan por mail o al celular: lo pone en la página sin mostrárselo al agente. Va con Playwright, dos veces: antes de tocar lo que lo manda,
// para que no salte en la barra, y con el campo vacío a la vista, para ponerlo. Los de bancos y pagos no los da: los pone uno. Va así:
//   async p => eval(await (await p.request.get('http://127.0.0.1:4796/codigo.js', { headers: { 'X-Isla': '1' } })).text())(p)
async (page) => {
  const de = marco => { try { return new URL(marco.url()).hostname } catch { return '' } }
  const isla = que => page.request.get(`http://127.0.0.1:4796/${que}?sitio=${sitio}`, { headers: { 'X-Isla': '1' }, timeout: 60000 }).catch(() => null)
  const CODIGO = ['autocomplete="one-time-code"', 'name*="otp" i', 'id*="otp" i', 'name*="2fa" i', 'name="code" i', 'name="token" i', 'name*="verif" i', 'id*="verif" i', 'aria-label*="código" i', 'aria-label*="code" i', 'placeholder*="código" i', 'placeholder*="code" i']
    .map(x => `input[${x}]:not([type=hidden]):not([type=password]):visible`).join(', ')
  let campo = null, marco = page.mainFrame()
  for (const f of page.frames()) { if (!de(f)) continue; const l = f.locator(CODIGO).first(); try { if (await l.count() && await l.isEditable() && !(await l.inputValue())) { campo = l; marco = f; break } } catch {} }
  const sitio = de(marco) // el de donde está el campo: una página metida adentro de otra no recibe el código de la de afuera, y una sin dirección no recibe ninguno
  if (!sitio) return 'esta página no tiene dirección'
  const r = await isla(campo ? 'para' : 'espero')
  if (!r) return 'la isla no contesta'
  if (r.status() !== 200) return await r.text() || `la isla no pudo: ${r.status()}`
  if (!campo) return `anotado: el próximo código de ${sitio} es tuyo. Tocá lo que lo manda y, con el campo vacío a la vista, corré esto de nuevo`
  const v = await r.text()
  if (de(marco) !== sitio) return 'la página cambió mientras esperaba: corré esto de nuevo'
  if (await campo.getAttribute('maxlength') === '1') { await campo.click(); await page.keyboard.type(v, { delay: 60 }) } else await campo.fill(v)
  return 'puesto: seguí con el botón de la página'
}
