//! O que se cola no terminal: a imagem vira arquivo, e o texto de várias linhas pede cuidado.
use super::raiz::raiz;
use std::{
    fs,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn pasta() -> PathBuf {
    raiz().join("colagens")
}

/// Grava a imagem da área de transferência e devolve o caminho, para o programa do terminal ler.
pub fn imagem(largura: u32, altura: u32, rgba: Vec<u8>) -> anyhow::Result<PathBuf> {
    let i = image::RgbaImage::from_raw(largura, altura, rgba).ok_or_else(|| anyhow::anyhow!("a imagem veio pela metade"))?;
    let mut b = std::io::Cursor::new(Vec::new());
    i.write_to(&mut b, image::ImageFormat::Png)?;
    let ms = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let p = pasta().join(format!("colagem-{ms}.png"));
    base::dados::gravar_bytes(&p, b.get_ref())?;
    Ok(p)
}

/// Tira as imagens coladas há mais de uma semana.
pub fn limpar() {
    for e in fs::read_dir(pasta()).into_iter().flatten().flatten() {
        let nome = e.file_name().to_string_lossy().into_owned();
        let velha = e.metadata().and_then(|m| m.modified()).ok().and_then(|q| q.elapsed().ok()).is_some_and(|i| i > Duration::from_secs(7 * 86400));
        if velha && nome.starts_with("colagem-") && nome.ends_with(".png") {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// Quantas linhas rodariam sozinhas se este texto fosse colado num shell sem colagem marcada.
pub fn linhas_que_rodam(t: &str) -> usize {
    t.trim_end_matches(['\r', '\n']).lines().count().max(1) - 1 + t.ends_with(['\r', '\n']) as usize
}

pub fn numa_linha(t: &str) -> String {
    t.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn conta_o_que_rodaria() {
        assert_eq!((linhas_que_rodam("ls"), linhas_que_rodam("ls\n"), linhas_que_rodam("a\nb"), linhas_que_rodam("a\r\nb\r\n")), (0, 1, 1, 2));
        assert_eq!(numa_linha("a \n\n  b\n"), "a b");
    }
}
