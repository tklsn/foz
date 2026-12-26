//! Leitura dos entregáveis: um arquivo Markdown da pasta do projeto, com os links entre eles.

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _,
    alert::Alert,
    button::{Button, ButtonVariants as _},
    h_flex,
    scroll::ScrollableElement as _,
    text::{TextView, TextViewState, TextViewStyle},
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, Entity, EventEmitter, FontWeight, Image, ImageFormat, Overflow, Pixels, SharedString,
    StyleRefinement, Window, div, px, relative, rems,
};

use super::documents::{documents, heading};
use super::finished::INDEX;
use super::layout::content_width;
use super::widgets::muted;

const LIST_WIDTH: Pixels = px(220.);
/// Com menos que isto para o texto, a lista deixa de ficar ao lado.
const MIN_TEXT: Pixels = px(480.);
/// Perto de 75 caracteres por linha: mais que isso cansa a leitura.
const MAX_TEXT: Pixels = px(680.);
/// Com menos que isto, o título ganha uma linha só para ele.
const HEADER_IN_ONE_LINE: Pixels = px(600.);
/// Abaixo disto por coluna, a tabela passa a rolar por dentro em vez de cortar.
const MIN_COLUMN: Pixels = px(100.);

/// Voltar para a tela de onde a leitura foi aberta.
pub struct Close;

/// O texto vem da IA e das discussões: uma imagem citada nele não pode fazer o app acessar um endereço.
static NO_IMAGE: LazyLock<Arc<Image>> = LazyLock::new(|| {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>"#;
    Arc::new(Image::from_bytes(ImageFormat::Svg, svg.to_vec()))
});

struct Page {
    /// Relativo à pasta do projeto.
    file: PathBuf,
    text: Result<SharedString, SharedString>,
    /// Criado ao aparecer. Guardado aqui, o ponto da leitura sobrevive à lista aberta por cima e ao redimensionar.
    view: Option<Entity<TextViewState>>,
}

/// Um item da lista ao lado.
struct Entry {
    title: SharedString,
    file: PathBuf,
    epic: bool,
}

pub struct Reader {
    dir: PathBuf,
    /// Vazia se a pasta não tem índice (só o briefing).
    entries: Vec<Entry>,
    /// Na janela estreita, a lista aberta no lugar do texto.
    listing: bool,
    /// O arquivo aberto é o último; os outros são o caminho de volta.
    pages: Vec<Page>,
}

impl EventEmitter<Close> for Reader {}

impl Reader {
    pub fn new(dir: &Path, file: &str) -> Self {
        let mut reader = Self { dir: dir.into(), entries: entries(dir), listing: false, pages: Vec::new() };
        reader.open(file.into());
        reader
    }

    fn open(&mut self, file: PathBuf) {
        let text = std::fs::read_to_string(self.dir.join(&file))
            .map(SharedString::from)
            .map_err(|error| format!("Não foi possível ler {}: {error}", file.display()).into());
        self.pages.push(Page { file, text, view: None });
    }

    #[cfg(test)]
    pub fn current(&self) -> Option<&Path> {
        self.pages.last().map(|page| page.file.as_path())
    }

    #[cfg(test)]
    pub fn view(&self) -> Option<Entity<TextViewState>> {
        self.pages.last().and_then(|page| page.view.clone())
    }

    /// Um documento escolhido na lista entra no histórico, como um link.
    fn show(&mut self, file: PathBuf, cx: &mut Context<Self>) {
        self.listing = false;
        if self.pages.last().is_none_or(|page| page.file != file) {
            self.open(file);
        }
        cx.notify();
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        self.pages.pop();
        if self.pages.is_empty() {
            cx.emit(Close);
        }
        cx.notify();
    }

    fn follow(&mut self, link: &str, cx: &mut Context<Self>) {
        if link.starts_with("https://") || link.starts_with("http://") {
            return cx.open_url(link);
        }
        if let Some(file) = self.pages.last().and_then(|page| linked_file(&self.dir, &page.file, link)) {
            self.open(file);
            cx.notify();
        }
    }
}

/// O arquivo Markdown que o link indica, se estiver dentro da pasta do projeto.
fn linked_file(dir: &Path, from: &Path, link: &str) -> Option<PathBuf> {
    let dir = dir.canonicalize().ok()?;
    let target = dir.join(from).parent()?.join(link).canonicalize().ok()?;
    let file = target.strip_prefix(&dir).ok()?;
    file.extension().is_some_and(|extension| extension == "md").then(|| file.to_path_buf())
}

/// Colunas da maior tabela, contadas nas linhas separadoras (`|---|---|`).
fn widest_table(text: &str) -> usize {
    let separator = |line: &&str| {
        line.contains('|') && line.contains('-') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
    };
    let columns = |line: &str| line.trim_matches('|').split('|').count();
    text.lines().map(str::trim).filter(separator).map(columns).max().unwrap_or(0)
}

/// Só o que o índice aponta e que o leitor aceitaria abrir por um link.
fn entries(dir: &Path) -> Vec<Entry> {
    let Ok(index) = std::fs::read_to_string(dir.join(INDEX)) else { return Vec::new() };
    let listed = documents(&index).into_iter().filter_map(|document| {
        let file = linked_file(dir, Path::new(INDEX), &document.link)?;
        Some(Entry { title: document.title.into(), file, epic: document.epic })
    });
    std::iter::once(Entry { title: "Índice".into(), file: INDEX.into(), epic: false }).chain(listed).collect()
}

impl Reader {
    fn list(&self, open: &Path, cx: &mut Context<Self>) -> Div {
        let mut list = v_flex().p_2().gap_0p5();
        let mut in_epics = false;
        for (ix, entry) in self.entries.iter().enumerate() {
            if entry.epic && !in_epics {
                list = list.child(muted("Épicos", cx).px_2().pt_3().font_weight(FontWeight::MEDIUM));
            } else if !entry.epic && in_epics {
                list = list.child(div().my_2().border_t_1().border_color(cx.theme().border));
            }
            in_epics = entry.epic;
            let file = entry.file.clone();
            list = list.child(
                Button::new(("doc", ix))
                    .ghost()
                    .small()
                    .w_full()
                    .h_auto()
                    .py_1()
                    .selected(entry.file == open)
                    .accessibility_label(entry.title.clone())
                    // A dica mostra o nome que as reticências escondem.
                    .tooltip(entry.title.clone())
                    .child(div().w_full().min_w_0().truncate().child(entry.title.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| this.show(file.clone(), cx))),
            );
        }
        v_flex().h_full().child(v_flex().size_full().overflow_y_scrollbar().child(list))
    }

    fn header(&self, page: &Page, list_button: bool, stacked: bool, cx: &mut Context<Self>) -> Div {
        let path = self.dir.join(&page.file);
        let file = page.file.display().to_string();
        let title = page.text.as_ref().ok().and_then(|text| heading(text)).unwrap_or(&file).to_string();
        let name = v_flex()
            .flex_1()
            .min_w_0()
            .child(div().truncate().text_sm().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(muted(file, cx).truncate().text_xs());
        // Sem largura, o título vai para baixo, para não ser cortado pelos botões.
        let (beside, below, space) =
            if stacked { (None, Some(name), Some(div().flex_1())) } else { (Some(name), None, None) };
        let buttons = h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new("reader-back")
                    .ghost()
                    .small()
                    .icon(IconName::ArrowLeft)
                    .label("Voltar")
                    .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
            )
            .when(list_button, |this| {
                this.child(
                    Button::new("reader-list")
                        .outline()
                        .small()
                        .icon(IconName::List)
                        .label("Documentos")
                        .selected(self.listing)
                        .aria_expanded(self.listing)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.listing = !this.listing;
                            cx.notify();
                        })),
                )
            })
            .children(beside)
            .children(space)
            .child(
                Button::new("reader-open")
                    .ghost()
                    .small()
                    .label("Abrir arquivo")
                    .tooltip("Abre no editor de Markdown do sistema")
                    .on_click(move |_, _, cx| cx.open_with_system(&path)),
            )
            .child(
                Button::new("reader-close")
                    .ghost()
                    .small()
                    .icon(IconName::X)
                    .tooltip("Fechar")
                    .accessibility_label("Fechar")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Close))),
            );
        v_flex().flex_none().gap_2().child(buttons).children(below)
    }

    fn text(&self, page: &Page, width: Pixels, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        match (&page.text, &page.view) {
            (Ok(text), Some(state)) => {
                // O cabeçalho de tabela do tema some no escuro.
                let mut style = TextViewStyle::default()
                    .paragraph_gap(rems(1.))
                    .table_head(StyleRefinement::default().text_color(cx.theme().foreground));
                if MIN_COLUMN * widest_table(text) as f32 > width {
                    let mut table = StyleRefinement::default();
                    table.overflow.x = Some(Overflow::Scroll);
                    style = style.table(table);
                }
                TextView::new(state)
                    .style(style)
                    .selectable(true)
                    .scrollable(true)
                    .image_source(|_| NO_IMAGE.clone().into())
                    .on_link_click(move |link, _, _, cx| view.update(cx, |this, cx| this.follow(link, cx)))
                    .into_any_element()
            }
            (Err(error), _) => Alert::error("reader-error", error.clone()).into_any_element(),
            (Ok(_), None) => div().into_any_element(),
        }
    }
}

impl Render for Reader {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(page) = self.pages.last_mut() else { return div() };
        if let (Ok(text), None) = (&page.text, &page.view) {
            page.view = Some(cx.new(|cx| TextViewState::markdown(text, cx)));
        }
        let Some(page) = self.pages.last() else { return div() };
        let width = content_width(window);
        let margin = if width < px(560.) { px(16.) } else { px(24.) };
        let has_list = !self.entries.is_empty();
        let beside = has_list && width - LIST_WIDTH - margin * 2. >= MIN_TEXT;
        let room = width - if beside { LIST_WIDTH } else { px(0.) } - margin * 2.;
        let column = room.min(MAX_TEXT);
        let side = beside
            .then(|| self.list(&page.file, cx).flex_none().w(LIST_WIDTH).border_r_1().border_color(cx.theme().border));
        let body = if !beside && self.listing {
            self.list(&page.file, cx).w_full().into_any_element()
        } else {
            div()
                .size_full()
                .text_size(px(15.))
                .line_height(relative(1.6))
                .child(self.text(page, column, cx))
                .into_any_element()
        };
        h_flex().size_full().items_start().children(side).child(
            v_flex().flex_1().min_w_0().h_full().px(margin).pt_2().child(
                // No meio do espaço: em telas largas o texto não fica perdido no canto.
                v_flex()
                    .size_full()
                    .max_w(MAX_TEXT)
                    .mx_auto()
                    .gap_4()
                    .child(self.header(page, has_list && !beside, column < HEADER_IN_ONE_LINE, cx))
                    .child(div().flex_1().min_h_0().w_full().child(body)),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{TestAppContext, WindowOptions};

    use super::*;

    fn project(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("foz-{name}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("epicos")).unwrap();
        std::fs::write(dir.join("README.md"), "# P\n\n- [A](epicos/01-a.md)\n").unwrap();
        std::fs::write(dir.join("epicos/01-a.md"), "# A\n").unwrap();
        std::fs::write(dir.join("projeto.deck.json"), "{}").unwrap();
        dir
    }

    #[test]
    fn follows_only_documents_of_the_project() {
        let dir = project("links");
        let link = |from: &str, link: &str| linked_file(&dir, Path::new(from), link);
        assert_eq!(link("README.md", "epicos/01-a.md"), Some("epicos/01-a.md".into()));
        assert_eq!(link("epicos/01-a.md", "../README.md"), Some("README.md".into()));
        for bad in ["projeto.deck.json", "nada.md", "/etc/hosts", "../../x.md", "file:///etc/hosts", ""] {
            assert_eq!(link("README.md", bad), None, "{bad}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn counts_the_columns_of_the_widest_table() {
        assert_eq!(widest_table("| a | b |\n| --- | :-: |\ntexto - solto\n\na|b|c\n-|-|-\n"), 3);
        assert_eq!(widest_table("---\n- item\n"), 0);
    }

    #[gpui_kit::test]
    fn goes_back_through_the_pages_and_closes(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let dir = project("leitor");
        let closed = Rc::new(Cell::new(false));
        let task = cx.update(|cx| {
            let (dir, closed) = (dir.clone(), closed.clone());
            gpui_kit::open_window(WindowOptions::default(), cx, move |_, cx| {
                let reader = cx.new(|_| Reader::new(&dir, "README.md"));
                cx.subscribe(&reader, move |_, _: &Close, _| closed.set(true)).detach();
                reader
            })
        });
        cx.run_until_parked();
        let (window, reader) = smol::block_on(task).unwrap();
        cx.update_window(window, |_, window, cx| {
            reader.update(cx, |reader, cx| reader.follow("epicos/01-a.md", cx));
            window.render_frame(cx);
            assert_eq!(reader.read(cx).pages.len(), 2);
            assert_eq!(reader.read(cx).pages[1].text.as_deref(), Ok("# A\n"));
            window.click("reader-back", cx);
            window.render_frame(cx);
            assert_eq!(reader.read(cx).pages.len(), 1);
            window.click("reader-back", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert!(closed.get());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
