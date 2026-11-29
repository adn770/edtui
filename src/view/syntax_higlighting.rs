use super::internal::InternalSpan;
use crate::syntect::{
    easy::HighlightLines,
    highlighting::{Color as SyntectColor, HighlightState, Theme, ThemeSet},
    parsing::{ParseState, SyntaxReference, SyntaxSet},
};
use crate::view::syntax_higlighting::SyntaxHighlighterError::{ExtensionNotFound, ThemeNotFound};
use crate::Lines;
use jagged::index::RowIndex;
use once_cell::sync::Lazy;
use ratatui_core::style::{Color, Style};
use std::collections::hash_map::DefaultHasher;
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use syntect::dumps::from_binary;

pub static SYNTAX_SET: Lazy<Arc<SyntaxSet>> =
    Lazy::new(|| Arc::new(SyntaxSet::load_defaults_newlines()));
pub static THEME_SET: Lazy<Arc<ThemeSet>> = Lazy::new(|| Arc::new(load_default_themes()));

fn load_default_themes() -> ThemeSet {
    from_binary(include_bytes!("../../assets/default.themedump"))
}

/// Syntax highlighter settings including theme and syntax.
///
/// Highlighting is stateful: the parser state carries from one line to the next, so lines
/// inside a block comment or a multi-line string are coloured as such. The highlighter caches
/// the state and colours of every line it has highlighted. On each render it finds the first
/// line whose text changed, drops the cache from there, and highlights only as far as the
/// bottom of the view.
///
/// # Sharing the cache
///
/// Clones of a highlighter share one cache. The cache is not keyed by buffer: a highlighter (or
/// its clones) used alternately for two different buffers still colours each correctly, but
/// highlights the view again on every switch, because each buffer invalidates the other's
/// lines. Use one highlighter per buffer, created separately rather than cloned, so that each
/// keeps its cache. Changing the theme or the grammar ([`Self::custom_theme`],
/// [`Self::custom_syntax_ref`], [`Self::theme`]) gives a highlighter with a new, empty cache.
#[derive(Clone)]
pub struct SyntaxHighlighter {
    theme: Theme,
    theme_set: Arc<ThemeSet>,
    syntax_ref: SyntaxReference,
    syntax_set: Arc<SyntaxSet>,
    convert: Option<ColorConversion>,
    cache: Arc<Mutex<LineCache>>,
}

/// A caller's function from a syntect colour to the colour drawn, shared by clones.
type ColorConversion = Arc<dyn Fn(SyntectColor) -> Color + Send + Sync>;

/// The highlighted lines of a buffer, from its first line on, in order.
#[derive(Default)]
struct LineCache {
    lines: Vec<CachedLine>,
    /// Lines highlighted through this cache so far, cumulative.
    #[cfg(test)]
    highlighted: usize,
}

struct CachedLine {
    /// Hash of the line's text, to find the first changed line.
    hash: u64,
    /// The colour and text of each piece, or `None` if syntect failed on the line.
    pieces: Option<Vec<(Color, String)>>,
    /// The state after the line, where the next line starts.
    end: LineState,
}

/// The syntect state between two lines.
#[derive(Clone)]
struct LineState {
    highlight: HighlightState,
    parse: ParseState,
}

fn hash_line(line: &[char]) -> u64 {
    let mut hasher = DefaultHasher::new();
    line.hash(&mut hasher);
    hasher.finish()
}

#[derive(Debug)]
pub enum SyntaxHighlighterError<'a> {
    ThemeNotFound(&'a str),
    ExtensionNotFound(&'a str),
}

impl SyntaxHighlighter {
    /// Creates a new [`SyntaxHighlighter`] with a given theme (e.g. "base16-ocean.dark")
    /// and an extension (e.g. "json").
    ///
    /// Syntax highlighting is currently highly experimental, and there might be breaking
    /// changes in the future.
    ///
    /// See [`Self::theme`] for a list of available themes.
    ///
    /// ## Example
    ///
    /// ```
    /// use edtui::SyntaxHighlighter;
    ///
    /// let syntax_highlighter = SyntaxHighlighter::new("dracula", "rs");
    /// ```
    pub fn new<'c>(theme: &'c str, extension: &'c str) -> Result<Self, SyntaxHighlighterError<'c>> {
        let theme_set = THEME_SET.clone();
        let syntax_set = SYNTAX_SET.clone();

        let theme = match theme_set.themes.get(theme) {
            Some(v) => v.clone(),
            None => return Err(ThemeNotFound(theme)),
        };

        let syntax_ref = match syntax_set.find_syntax_by_extension(extension) {
            Some(v) => v.clone(),
            None => return Err(ExtensionNotFound(extension)),
        };

        Ok(Self::with_sets(theme, theme_set, syntax_ref, syntax_set))
    }

    /// Creates a new [`SyntaxHighlighter`] with a given custom given Theme and SyntaxReference
    ///
    /// Syntax highlighting is currently highly experimental, and there might be breaking
    /// changes in the future.
    ///
    /// ## Example
    ///
    /// ```
    /// use syntect::highlighting::Theme;
    /// use syntect::parsing::{SyntaxDefinition, SyntaxSetBuilder};
    /// use edtui::SyntaxHighlighter;
    /// use edtui::{THEME_SET, SYNTAX_SET};
    ///
    /// let theme = Theme::default(); // My custom theme
    /// let mut syntax_set_builder = SyntaxSetBuilder::new(); // My custom syntax set builder
    /// syntax_set_builder.add_plain_text_syntax(); // Add your syntax
    /// let syntax_set = syntax_set_builder.build(); // My custom syntax set
    /// let syntax_ref = syntax_set.syntaxes().first().unwrap().clone(); // My custom syntax reference
    /// let syntax_highlighter = SyntaxHighlighter::with_sets(theme, THEME_SET.clone(), syntax_ref, SYNTAX_SET.clone());
    /// ```
    #[must_use]
    pub fn with_sets(
        theme: Theme,
        theme_set: Arc<ThemeSet>,
        syntax_ref: SyntaxReference,
        syntax_set: Arc<SyntaxSet>,
    ) -> SyntaxHighlighter {
        Self {
            theme,
            theme_set,
            syntax_ref,
            syntax_set,
            convert: None,
            cache: Arc::default(),
        }
    }

    /// Sets the function that turns each syntect foreground colour, with its alpha, into the
    /// colour drawn. Without one, a colour `(r, g, b)` is drawn as `Color::Rgb(r, g, b)`.
    ///
    /// The result may be any ratatui colour, `Color::Indexed` or `Color::Reset` included, so a
    /// program can fit theme colours to the terminal's colour depth or decode themes that
    /// store a palette index in `r`. The function is kept by clones and by
    /// [`Self::custom_theme`], [`Self::custom_syntax_ref`] and [`Self::theme`].
    ///
    /// The returned highlighter has a new, empty cache, not shared with `self` or its clones,
    /// whose cached colours were converted by the previous function.
    #[must_use]
    pub fn color_map<F>(mut self, convert: F) -> Self
    where
        F: Fn(SyntectColor) -> Color + Send + Sync + 'static,
    {
        self.convert = Some(Arc::new(convert));
        self.with_new_cache()
    }

    /// Set a custom theme. If you would like to use a predefined
    /// theme use [`theme_by_name`].
    ///
    /// The returned highlighter has a new, empty cache, not shared with `self` or its clones,
    /// whose cached colours belong to the previous theme.
    #[must_use]
    pub fn custom_theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self.with_new_cache()
    }

    /// Set a custom syntax, the grammar used to parse the text.
    ///
    /// The returned highlighter has a new, empty cache, not shared with `self` or its clones,
    /// whose cached states belong to the previous grammar.
    #[must_use]
    pub fn custom_syntax_ref(mut self, syntax_ref: SyntaxReference) -> Self {
        self.syntax_ref = syntax_ref;
        self.with_new_cache()
    }

    /// Detaches the highlighter from the cache it shares with its clones, whose colours were
    /// computed with another theme or grammar.
    fn with_new_cache(mut self) -> Self {
        self.cache = Arc::default();
        self
    }

    /// Set a theme by name, e.g. , e.g. "base16-ocean.dark".
    ///
    /// # Available themes
    /// "`1337`"
    /// "`OneHalfDark`"
    /// "`OneHalfLight`"
    /// "`Tomorrow`"
    /// "`agola-dark`"
    /// "`ascetic-white`"
    /// "`axar`"
    /// "`ayu-dark`"
    /// "`ayu-light`"
    /// "`ayu-mirage`"
    /// "`base16-atelierdune-light`"
    /// "`base16-ocean-dark`"
    /// "`base16-ocean-light`"
    /// "`bbedit`"
    /// "`boron`"
    /// "`charcoal`"
    /// "`cheerfully-light`"
    /// "`classic-modified`"
    /// "`demain`"
    /// "`dimmed-fluid`"
    /// "`dracula`"
    /// "`gray-matter-dark`"
    /// "`green`"
    /// "`gruvbox-dark`"
    /// "`gruvbox-light`"
    /// "`idle`"
    /// "`inspired-github`"
    /// "`ir-white`"
    /// "`kronuz`"
    /// "`material-dark`"
    /// "`material-light`"
    /// "`monokai`"
    /// "`nord`"
    /// "`nyx-bold`"
    /// "`one-dark`"
    /// "`railsbase16-green-screen-dark`"
    /// "`solarized-dark`"
    /// "`solarized-light`"
    /// "`subway-madrid`"
    /// "`subway-moscow`"
    /// "`two-dark`"
    /// "`visual-studio-dark`"
    /// "`zenburn`"
    ///
    /// The returned highlighter has a new, empty cache, not shared with `self` or its clones.
    pub fn theme(mut self, theme: &'_ str) -> Result<Self, SyntaxHighlighterError<'_>> {
        let theme = match self.theme_set.themes.get(theme) {
            Some(v) => v.clone(),
            None => return Err(ThemeNotFound(theme)),
        };

        self.theme = theme;

        Ok(self.with_new_cache())
    }

    /// Set the active extension for syntax highlighting, e.g. "json". The returned highlighter
    /// has a new, empty cache, not shared with `self` or its clones.
    pub(crate) fn extension(
        mut self,
        extension: &'_ str,
    ) -> Result<Self, SyntaxHighlighterError<'_>> {
        let syntax_ref = match self.syntax_set.find_syntax_by_extension(extension) {
            Some(v) => v.clone(),
            None => return Err(ExtensionNotFound(extension)),
        };

        self.syntax_ref = syntax_ref;

        Ok(self.with_new_cache())
    }

    /// Number of lines highlighted so far through this highlighter's cache, which its clones
    /// share. Test-only.
    #[cfg(test)]
    pub(crate) fn highlighted_line_count(&self) -> usize {
        self.lock_cache().highlighted
    }

    fn lock_cache(&self) -> MutexGuard<'_, LineCache> {
        // The cache holds no invariant a panic could break halfway, so a poisoned lock is safe.
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Drops the cached lines from the first one whose text differs from `lines`. Called once
    /// per render, before [`Self::highlight_line`].
    pub(super) fn invalidate_changed(&self, lines: &Lines) {
        let mut cache = self.lock_cache();
        let unchanged = cache
            .lines
            .iter()
            .zip(lines.iter_row())
            .take_while(|(cached, line)| cached.hash == hash_line(line))
            .count();
        cache.lines.truncate(unchanged);
    }

    /// Highlights line `row` of `lines`, continuing from the cached state of the line above.
    /// Lines between the end of the cache and `row` are highlighted on the way and cached.
    pub(super) fn highlight_line(
        &self,
        lines: &Lines,
        row: usize,
        base_style: &Style,
    ) -> Vec<InternalSpan> {
        let mut cache = self.lock_cache();
        while cache.lines.len() <= row {
            let Some(line) = lines.get(RowIndex::new(cache.lines.len())) else {
                break;
            };
            let first_state;
            let start = match cache.lines.last() {
                Some(cached) => &cached.end,
                None => {
                    first_state = self.first_line_state();
                    &first_state
                }
            };
            let cached = self.highlight_from(start, line);
            cache.lines.push(cached);
            #[cfg(test)]
            {
                cache.highlighted += 1;
            }
        }

        if let Some(pieces) = cache.lines.get(row).and_then(|c| c.pieces.as_ref()) {
            return pieces
                .iter()
                .map(|(color, text)| InternalSpan::new(text.clone(), &Style::default().fg(*color)))
                .collect();
        }
        let text: String = lines
            .get(RowIndex::new(row))
            .map(|line| line.iter().collect())
            .unwrap_or_default();
        vec![InternalSpan::new(text, base_style)]
    }

    /// The state at the start of the first line of a buffer.
    fn first_line_state(&self) -> LineState {
        let (highlight, parse) = HighlightLines::new(&self.syntax_ref, &self.theme).state();
        LineState { highlight, parse }
    }

    /// The colour drawn for the syntect colour `fg`.
    fn to_color(&self, fg: SyntectColor) -> Color {
        match &self.convert {
            Some(convert) => convert(fg),
            None => Color::Rgb(fg.r, fg.g, fg.b),
        }
    }

    /// Highlights one line from the state `start` left by the line above.
    fn highlight_from(&self, start: &LineState, line: &[char]) -> CachedLine {
        let LineState { highlight, parse } = start.clone();
        let mut highlighter = HighlightLines::from_state(&self.theme, highlight, parse);
        // The grammars of syntect's "newlines" sets, edtui's default among them, expect each line
        // with its terminator: without it a `//` or `#` comment would run on into the next line.
        let mut text: String = line.iter().collect();
        text.push('\n');
        let pieces = highlighter
            .highlight_line(&text, &self.syntax_set)
            .ok()
            .map(|ranges| {
                ranges
                    .into_iter()
                    .map(|(style, piece)| {
                        (
                            self.to_color(style.foreground),
                            piece.trim_end_matches('\n').to_string(),
                        )
                    })
                    .filter(|(_, piece)| !piece.is_empty())
                    .collect()
            });
        // A line syntect fails on leaves the state as it was, so the lines below still parse.
        let end = if pieces.is_some() {
            let (highlight, parse) = highlighter.state();
            LineState { highlight, parse }
        } else {
            start.clone()
        };
        CachedLine {
            hash: hash_line(line),
            pieces,
            end,
        }
    }
}

impl Display for SyntaxHighlighterError<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            ThemeNotFound(theme) => write!(f, "Could not find theme {}", theme),
            ExtensionNotFound(extension) => write!(f, "Could not find extension {}", extension),
        }
    }
}

impl Error for SyntaxHighlighterError<'_> {}
