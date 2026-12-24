//! Ícone da bandeja pelo StatusNotifierItem, que o KDE mostra direto.
use crate::sistema::{LinhaDaBandeja, RetratoDaBandeja, app, entregar};
use image::imageops::{FilterType, resize};
use ksni::{MenuItem, blocking::TrayMethods, menu::StandardItem};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

struct Desenho {
    retrato: RetratoDaBandeja,
    desenhos: Vec<Vec<ksni::Icon>>,
    ligada: Arc<AtomicBool>,
}

fn tamanhos(png: &[u8]) -> Vec<ksni::Icon> {
    let Ok(img) = image::load_from_memory(png) else { return vec![] };
    let img = img.to_rgba8();
    [22u32, 32, 44, 64]
        .into_iter()
        .map(|n| ksni::Icon {
            width: n as i32,
            height: n as i32,
            data: resize(&img, n, n, FilterType::Lanczos3).pixels().flat_map(|p| [p[3], p[0], p[1], p[2]]).collect(),
        })
        .collect()
}

impl ksni::Tray for Desenho {
    fn id(&self) -> String {
        app().id.into()
    }
    fn title(&self) -> String {
        app().nome.into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.desenhos.get(self.retrato.desenho).cloned().unwrap_or_default()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: app().nome.into(), description: self.retrato.texto.clone(), ..Default::default() }
    }
    fn activate(&mut self, _: i32, _: i32) {
        entregar("mostrar");
    }
    fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
        self.ligada.store(false, Ordering::Relaxed);
        // Sem bandeja a janela é o único jeito de achar o app.
        entregar("mostrar");
        true
    }
    fn watcher_online(&self) {
        self.ligada.store(true, Ordering::Relaxed);
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        self.retrato
            .menu
            .iter()
            .map(|linha| match linha.clone() {
                None => MenuItem::Separator,
                Some(LinhaDaBandeja { rotulo, icone, comando, ligada }) => StandardItem {
                    label: rotulo.replace('_', "__"),
                    icon_name: icone.into(),
                    enabled: ligada,
                    activate: Box::new(move |_: &mut Self| entregar(&comando)),
                    ..Default::default()
                }
                .into(),
            })
            .collect()
    }
}

/// O ícone na bandeja. Some quando é descartado.
pub struct Bandeja {
    alca: ksni::blocking::Handle<Desenho>,
    ligada: Arc<AtomicBool>,
    ultimo: std::sync::Mutex<RetratoDaBandeja>,
}

impl Bandeja {
    /// Os desenhos são PNGs, e o retrato diz qual deles vale.
    pub fn ligar(desenhos: &[&[u8]], retrato: RetratoDaBandeja) -> Option<Self> {
        let ligada = Arc::new(AtomicBool::new(true));
        let d = Desenho { retrato: retrato.clone(), desenhos: desenhos.iter().map(|d| tamanhos(d)).collect(), ligada: ligada.clone() };
        Some(Self { alca: d.spawn().ok()?, ligada, ultimo: retrato.into() })
    }

    /// Verdade enquanto a pessoa pode ver o ícone.
    pub fn visivel(&self) -> bool {
        self.ligada.load(Ordering::Relaxed) && !self.alca.is_closed()
    }

    pub fn atualizar(&self, retrato: RetratoDaBandeja) {
        let mut ultimo = self.ultimo.lock().unwrap();
        if *ultimo != retrato {
            *ultimo = retrato.clone();
            self.alca.update(|d| d.retrato = retrato);
        }
    }
}

impl Drop for Bandeja {
    fn drop(&mut self) {
        self.alca.shutdown();
    }
}
