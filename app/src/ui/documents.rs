//! Os documentos de um projeto, lidos dos links do índice (`README.md`) da pasta. Só funções puras.

#[derive(Debug, PartialEq)]
pub struct Document {
    pub title: String,
    /// Como está no link: quem abre confere se fica dentro da pasta.
    pub link: String,
    pub epic: bool,
}

/// As linhas `- [Título](arquivo.md)`, na ordem do índice.
pub fn documents(index: &str) -> Vec<Document> {
    index
        .lines()
        .filter_map(|line| {
            let (title, link) = line.trim().strip_prefix("- [")?.strip_suffix(')')?.rsplit_once("](")?;
            let epic = link.starts_with("epicos/");
            // Sob o título “Épicos”, repetir “Épico:” em cada linha não ajuda.
            let title = title.strip_prefix("Épico: ").filter(|_| epic).unwrap_or(title);
            Some(Document { title: title.into(), link: link.into(), epic })
        })
        .collect()
}

/// O primeiro `# Título` do documento.
pub fn heading(text: &str) -> Option<&str> {
    text.lines().find_map(|line| line.strip_prefix("# ")).map(str::trim).filter(|title| !title.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_links_of_the_index() {
        let index =
            "# P\n\n- [Briefing](00-briefing.md)\n- [Épico: Busca: [beta]](epicos/01-busca.md)\ntexto\n- solto\n";
        let found = documents(index);
        assert_eq!(
            found,
            [
                Document { title: "Briefing".into(), link: "00-briefing.md".into(), epic: false },
                Document { title: "Busca: [beta]".into(), link: "epicos/01-busca.md".into(), epic: true },
            ]
        );
    }

    #[test]
    fn finds_the_title_of_a_document() {
        assert_eq!(heading("intro\n## Não\n# Sim \n"), Some("Sim"));
        assert_eq!(heading("sem título"), None);
    }
}
