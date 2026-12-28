//! La isla contada para quien no la mira: un lector de pantalla, un agente, las pruebas. Cada botón con su nombre, su lugar y lo que hace, y todo lo que dice.
//! Sale de la misma lista que usa el mouse. Windows pregunta en el hilo de la pantalla y se le contesta con lo que hay en ese momento.
#![allow(non_upper_case_globals)] // los nombres son los de Windows
use crate::letras::firma_de;
use crate::*;
use std::collections::HashMap;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};

/// La ventana entera, un botón o un texto. El número cuenta los iguales: dos lugares pueden hacer lo mismo, y un botón decir varias cosas.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Cual {
    Ventana,
    Boton(Que, usize),
    Texto(Option<(Que, usize)>, usize),
}
impl Cual {
    fn padre(&self) -> Option<Cual> {
        match self {
            Cual::Ventana => None,
            Cual::Texto(Some((q, n)), _) => Some(Cual::Boton(q.clone(), *n)),
            _ => Some(Cual::Ventana),
        }
    }
}

struct Hay {
    cual: Cual,
    /// En la pantalla.
    m: Marco,
    dice: String,
    /// Un texto no tiene.
    papel: Option<Papel>,
}
fn lo_que_hay(v: &Vista) -> Vec<Hay> {
    let mut van: HashMap<Cual, usize> = HashMap::new();
    let mut otro = |c: Cual| {
        let n = van.entry(c).or_default();
        *n += 1;
        *n - 1
    };
    let mut hay: Vec<Hay> = v.botones().into_iter().map(|(m, b)| Hay { cual: Cual::Boton(b.que.clone(), otro(Cual::Boton(b.que, 0))), m, dice: b.nombre, papel: Some(b.papel) }).collect();
    let botones = hay.len();
    for (m, dice) in v.textos() {
        let de = hay[..botones].iter().rev().find(|b| b.m.tiene(m.x + m.w / 2., m.y + m.h / 2.)).and_then(|b| match &b.cual {
            Cual::Boton(q, n) => Some((q.clone(), *n)),
            _ => None,
        });
        hay.push(Hay { cual: Cual::Texto(de.clone(), otro(Cual::Texto(de, 0))), m, dice, papel: None });
    }
    hay
}

/// Una de esas cosas. No guarda nada de lo que muestra: si ya no está, contesta que no está.
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot, IInvokeProvider, IRangeValueProvider, Agile = false)]
struct Parte {
    h: isize,
    cual: Cual,
}

pub fn de(h: HWND) -> IRawElementProviderSimple {
    Parte { h: h.0 as isize, cual: Cual::Ventana }.into()
}
fn no_esta() -> Error {
    HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32).into()
}
/// No es un error: no hay ninguno.
fn ninguno<T>() -> Result<T> {
    Err(Error::empty())
}

impl Parte {
    fn otra(&self, cual: Cual) -> Parte {
        Parte { h: self.h, cual }
    }
    fn mira<R>(&self, f: impl FnOnce(&Vista) -> Option<R>) -> Result<R> {
        con(|i| f(i.vistas.iter().find(|v| v.h.0 as isize == self.h)?)).flatten().ok_or_else(no_esta)
    }
    fn yo(&self) -> Result<Hay> {
        self.mira(|v| lo_que_hay(v).into_iter().find(|x| x.cual == self.cual))
    }
}

impl IRawElementProviderSimple_Impl for Parte_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions(ProviderOptions_ServerSideProvider.0 | ProviderOptions_UseComThreading.0))
    }
    fn GetPatternProvider(&self, que: UIA_PATTERN_ID) -> Result<IUnknown> {
        if self.cual == Cual::Ventana {
            return ninguno();
        }
        let yo = self.otra(self.cual.clone());
        match (que, self.yo()?.papel) {
            (UIA_InvokePatternId, Some(Papel::Boton | Papel::Renglon)) => IInvokeProvider::from(yo).cast(),
            (UIA_RangeValuePatternId, Some(Papel::Corredera(_))) => IRangeValueProvider::from(yo).cast(),
            _ => ninguno(),
        }
    }
    fn GetPropertyValue(&self, que: UIA_PROPERTY_ID) -> Result<VARIANT> {
        if self.cual == Cual::Ventana || !matches!(que, UIA_NamePropertyId | UIA_ControlTypePropertyId | UIA_IsPasswordPropertyId) {
            return Ok(VARIANT::default()); // lo contesta Windows
        }
        let yo = self.yo()?;
        Ok(match que {
            UIA_NamePropertyId => yo.dice.as_str().into(),
            UIA_IsPasswordPropertyId => matches!(self.cual, Cual::Boton(Que::Clave, _)).into(),
            _ => match yo.papel {
                None => UIA_TextControlTypeId,
                Some(Papel::Corredera(_)) => UIA_SliderControlTypeId,
                Some(Papel::Campo) => UIA_EditControlTypeId,
                _ => UIA_ButtonControlTypeId,
            }
            .0
            .into(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        if self.cual == Cual::Ventana { unsafe { UiaHostProviderFromHwnd(hw(self.h)) } } else { ninguno() }
    }
}
impl IRawElementProviderFragment_Impl for Parte_Impl {
    fn Navigate(&self, hacia: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let padre = self.cual.padre();
        let va = if hacia == NavigateDirection_Parent {
            padre
        } else {
            let adentro = matches!(hacia, NavigateDirection_FirstChild | NavigateDirection_LastChild);
            let Some(de) = (if adentro { Some(self.cual.clone()) } else { padre }) else { return ninguno() };
            let mut son = self.mira(|v| Some(lo_que_hay(v)))?.into_iter().map(|x| x.cual).filter(|c| c.padre().as_ref() == Some(&de));
            match hacia {
                NavigateDirection_FirstChild => son.next(),
                NavigateDirection_LastChild => son.last(),
                NavigateDirection_NextSibling => son.skip_while(|c| *c != self.cual).nth(1),
                _ => son.take_while(|c| *c != self.cual).last(),
            }
        };
        va.map_or_else(ninguno, |c| Ok(self.otra(c).into()))
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        if self.cual == Cual::Ventana {
            return ninguno();
        }
        let f = firma_de(&self.cual);
        unsafe {
            let v = SafeArrayCreateVector(VT_I4, 0, 3);
            for (i, n) in [UiaAppendRuntimeId as i32, (f >> 32) as i32, f as i32].iter().enumerate() {
                SafeArrayPutElement(v, &(i as i32), n as *const i32 as _)?;
            }
            Ok(v)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let m = if self.cual == Cual::Ventana { self.mira(|v| Some(Marco::nuevo(v.r.left as f32, v.r.top as f32, (v.r.right - v.r.left) as f32, (v.r.bottom - v.r.top) as f32)))? } else { self.yo()?.m };
        Ok(UiaRect { left: m.x as f64, top: m.y as f64, width: m.w as f64, height: m.h as f64 })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        ninguno()
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.otra(Cual::Ventana).into())
    }
}
impl IRawElementProviderFragmentRoot_Impl for Parte_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let q = self.mira(|v| Some(v.en(x as f32 - v.r.left as f32, y as f32 - v.r.top as f32, false).map(|b| b.0.que.clone())))?;
        Ok(self.otra(q.map_or(Cual::Ventana, |q| Cual::Boton(q, 0))).into())
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        ninguno()
    }
}
impl IInvokeProvider_Impl for Parte_Impl {
    /// Contesta en el momento: lo que haga el botón viene después.
    fn Invoke(&self) -> Result<()> {
        self.yo()?;
        if let Cual::Boton(q, _) = self.cual.clone() {
            avisar(move |i| i.tocar(q));
        }
        Ok(())
    }
}
impl IRangeValueProvider_Impl for Parte_Impl {
    fn SetValue(&self, a: f64) -> Result<()> {
        if let Cual::Boton(Que::Tira(m), _) = self.cual {
            avisar(move |i| {
                i.poner_tira(m, a.round() as i32);
                i.ensuciar(BARRA);
            });
        }
        Ok(())
    }
    fn Value(&self) -> Result<f64> {
        match self.yo()?.papel {
            Some(Papel::Corredera(v)) => Ok(v as f64),
            _ => Err(no_esta()),
        }
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(false.into())
    }
    fn Maximum(&self) -> Result<f64> {
        Ok(100.)
    }
    fn Minimum(&self) -> Result<f64> {
        Ok(0.)
    }
    fn LargeChange(&self) -> Result<f64> {
        Ok(10.)
    }
    fn SmallChange(&self) -> Result<f64> {
        Ok(2.)
    }
}
