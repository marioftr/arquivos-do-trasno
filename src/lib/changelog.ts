// Rexistro de cambios que se ve na app (Novidades) e que se usa como texto de cada release en GitHub. Cada versión nova engádese arriba.
// Escríbese en galego, castelán e inglés porque se le tal cal, sen pasar polo dicionario.
// Criterio: unha liña por función, só o que é novo para quen usa a app (sen detalles internos), e os arranxos e retoques
// pequenos agrúpanse nunha soa liña («Corrixidos pequenos erros…», «Mellorada a apariencia xeral»).

export type Kind = "new" | "better" | "fixed";
export interface Change {
  kind: Kind;
  gl: string;
  es: string;
  en: string;
}
export interface Release {
  version: string;
  date: string; // AAAA-MM-DD
  title: { gl: string; es: string; en: string };
  changes: Change[];
}

export const CHANGELOG: Release[] = [
  {
    version: "0.3.1",
    date: "2026-12-15",
    title: {
      gl: "Arranxos en libros e cómics",
      es: "Arreglos en libros y cómics",
      en: "Fixes for books and comics",
    },
    changes: [
      { kind: "fixed", gl: "O visor de libros abre o capítulo que toca aínda que o libro comece por unha portada sen texto, e os libros ou cómics estragados dan un erro claro en vez de fallar.", es: "El visor de libros abre el capítulo que toca aunque el libro empiece por una portada sin texto, y los libros o cómics estropeados dan un error claro en vez de fallar.", en: "The book viewer opens the right chapter even when the book starts with a cover page without text, and damaged books or comics give a clear error instead of failing." },
      { kind: "fixed", gl: "Ao pasar un libro a Markdown, os parágrafos que empezan por un guión, un número ou «#» xa non se len como listas ou títulos.", es: "Al pasar un libro a Markdown, los párrafos que empiezan por un guion, un número o «#» ya no se leen como listas o títulos.", en: "When converting a book to Markdown, paragraphs starting with a dash, a number or “#” are no longer read as lists or headings." },
      { kind: "better", gl: "Ao unir vídeos recodificando, os de móbil en vertical consérvanse en vertical. Corrixidos pequenos erros ao pasar texto a EPUB e ao extraer páxinas de cómics.", es: "Al unir vídeos recodificando, los de móvil en vertical se conservan en vertical. Corregidos pequeños errores al pasar texto a EPUB y al extraer páginas de cómics.", en: "When joining videos with re-encoding, vertical phone videos stay vertical. Fixed small errors when converting text to EPUB and extracting comic pages." },
    ],
  },
  {
    version: "0.3.0",
    date: "2026-12-15",
    title: {
      gl: "Libros, cómics e fluxos de vídeo",
      es: "Libros, cómics y flujos de vídeo",
      en: "Books, comics and video flows",
    },
    changes: [
      { kind: "new", gl: "Libros EPUB e FB2 e cómics CBZ: visor, información, conversión a TXT, Markdown, PDF ou EPUB, extraer a portada e as imaxes, comprimir as imaxes e, nos EPUB, editar os metadatos e a portada.", es: "Libros EPUB y FB2 y cómics CBZ: visor, información, conversión a TXT, Markdown, PDF o EPUB, extraer la portada y las imágenes, comprimir las imágenes y, en los EPUB, editar los metadatos y la portada.", en: "EPUB and FB2 books and CBZ comics: viewer, information, conversion to TXT, Markdown, PDF or EPUB, extracting the cover and images, compressing the images and, for EPUB, editing the metadata and cover." },
      { kind: "new", gl: "Os fluxos de vídeo poden unir varios vídeos nun só (sen recodificar ou recodificando, como queiras) e limitar o tamaño do resultado, por exemplo por baixo de 2 GB.", es: "Los flujos de vídeo pueden unir varios vídeos en uno (sin recodificar o recodificando, como quieras) y limitar el tamaño del resultado, por ejemplo por debajo de 2 GB.", en: "Video flows can join several videos into one (with or without re-encoding, as you prefer) and limit the size of the result, for example under 2 GB." },
      { kind: "better", gl: "Os termos de uso e a privacidade aclaran que a app é só unha ferramenta e que o uso dos ficheiros é responsabilidade de quen os usa.", es: "Los términos de uso y la privacidad aclaran que la app es solo una herramienta y que el uso de los archivos es responsabilidad de quien los usa.", en: "The terms of use and privacy policy make clear that the app is only a tool and that how files are used is the user's responsibility." },
    ],
  },
  {
    version: "0.2.9",
    date: "2026-12-14",
    title: {
      gl: "Metadatos de PDF",
      es: "Metadatos de PDF",
      en: "PDF metadata",
    },
    changes: [
      { kind: "new", gl: "Os PDF teñen unha pestana «Metadatos» para ler e editar o título, a autoría, as palabras clave, o idioma e o XMP (o que escriben Canva, Word ou Acrobat), nun ficheiro novo.", es: "Los PDF tienen una pestaña «Metadatos» para leer y editar el título, la autoría, las palabras clave, el idioma y el XMP (lo que escriben Canva, Word o Acrobat), en un archivo nuevo.", en: "PDFs have a “Metadata” tab to read and edit the title, author, keywords, language and XMP (what Canva, Word or Acrobat write), into a new file." },
      { kind: "better", gl: "A información do PDF amosa o título e o idioma no resumo, e o idioma do catálogo e o XMP completo na vista avanzada.", es: "La información del PDF muestra el título y el idioma en el resumen, y el idioma del catálogo y el XMP completo en la vista avanzada.", en: "PDF information shows the title and language in the summary, and the catalog language and full XMP in the advanced view." },
    ],
  },
  {
    version: "0.2.8",
    date: "2026-12-14",
    title: {
      gl: "Explicacións máis claras e lotes por tipo",
      es: "Explicaciones más claras y lotes por tipo",
      en: "Clearer explanations and per-type batches",
    },
    changes: [
      { kind: "better", gl: "«Buscar actualizacións» só busca: se hai versión nova, ofrece o botón «Descargar e instalar».", es: "«Buscar actualizaciones» solo busca: si hay versión nueva, ofrece el botón «Descargar e instalar».", en: "“Check for updates” only checks: if there is a new version, it offers a “Download and install” button." },
      { kind: "better", gl: "Axustes → Lotes ten «Imaxes á vez» e «Vídeos á vez» por separado.", es: "Ajustes → Lotes tiene «Imágenes a la vez» y «Vídeos a la vez» por separado.", en: "Settings → Batches has separate “Images at once” and “Videos at once”." },
      { kind: "better", gl: "Códec, velocidade de compresión e «Codificar con» ao comprimir vídeo explican mellor o que fan, e a pestana Fluxo ten icona propia.", es: "Códec, velocidad de compresión y «Codificar con» al comprimir vídeo explican mejor lo que hacen, y la pestaña Flujo tiene icono propio.", en: "Codec, compression speed and “Encode with” in video compression explain better what they do, and the Flow tab has its own icon." },
    ],
  },
  {
    version: "0.2.7",
    date: "2026-12-13",
    title: {
      gl: "Fluxos, cola de procesos, GPU e cartafol vixiado",
      es: "Flujos, cola de procesos, GPU y carpeta vigilada",
      en: "Flows, process queue, GPU and watched folder",
    },
    changes: [
      { kind: "new", gl: "Pestana «Fluxo» en imaxes e vídeos: varios pasos seguidos sobre cada ficheiro, gardados co seu nome.", es: "Pestaña «Flujo» en imágenes y vídeos: varios pasos seguidos sobre cada archivo, guardados con su nombre.", en: "A “Flow” tab for images and videos: several steps in a row on each file, saved by name." },
      { kind: "new", gl: "Cartafol vixiado (Axustes): os ficheiros novos que caen nun cartafol pasan por un fluxo e saen en «Procesados».", es: "Carpeta vigilada (Ajustes): los archivos nuevos que caen en una carpeta pasan por un flujo y salen en «Procesados».", en: "Watched folder (Settings): new files dropped in a folder go through a flow and come out in “Procesados”." },
      { kind: "new", gl: "Comprimir vídeo con H.264, H.265 ou AV1, velocidade, dúas pasadas e aceleración por GPU (NVIDIA, Intel ou AMD).", es: "Comprimir vídeo con H.264, H.265 o AV1, velocidad, dos pasadas y aceleración por GPU (NVIDIA, Intel o AMD).", en: "Compress video with H.264, H.265 or AV1, speed, two passes and GPU acceleration (NVIDIA, Intel or AMD)." },
      { kind: "new", gl: "Procesos en cola: os traballos agardan a súa vez e pódense adiantar, atrasar, quitar e reintentar; os lotes teñen «Ficheiros á vez».", es: "Procesos en cola: los trabajos esperan su turno y se pueden adelantar, atrasar, quitar y reintentar; los lotes tienen «Archivos a la vez».", en: "Queued processes: jobs wait their turn and can be moved up, moved down, removed and retried; batches have “Files at once”." },
      { kind: "new", gl: "Comprimir amosa o resultado no visor, e «Comparar» pon o orixinal e o resultado a cada lado dun divisor (tamén en Restaurar).", es: "Comprimir muestra el resultado en el visor, y «Comparar» pone el original y el resultado a cada lado de un divisor (también en Restaurar).", en: "Compress shows the result in the viewer, and “Compare” puts the original and the result on each side of a slider (also in Restore)." },
      { kind: "new", gl: "Transcribir pode traducir os subtítulos de camiño (galego, español, inglés ou catalán).", es: "Transcribir puede traducir los subtítulos de paso (gallego, español, inglés o catalán).", en: "Transcribe can translate the subtitles along the way (Galician, Spanish, English or Catalan)." },
    ],
  },
  {
    version: "0.2.6",
    date: "2026-11-29",
    title: {
      gl: "Píxeles nítidos no visor",
      es: "Píxeles nítidos en el visor",
      en: "Sharp pixels in the viewer",
    },
    changes: [
      { kind: "new", gl: "O visor de imaxes ten un botón «Píxeles»: ao ampliar, cada píxel vese como un cadrado nítido (útil en pixel art).", es: "El visor de imágenes tiene un botón «Píxeles»: al ampliar, cada píxel se ve como un cuadrado nítido (útil en pixel art).", en: "The image viewer has a “Pixels” button: when zoomed in, each pixel shows as a sharp square (handy for pixel art)." },
      { kind: "better", gl: "O menú do clic dereito do Explorador queda sempre ligado á copia instalada da app.", es: "El menú del clic derecho del Explorador queda siempre ligado a la copia instalada de la app.", en: "The Explorer right-click menu always stays tied to the installed copy of the app." },
    ],
  },
  {
    version: "0.2.5",
    date: "2026-11-28",
    title: {
      gl: "Primeira execución guiada e textos en singular e plural",
      es: "Primera ejecución guiada y textos en singular y plural",
      en: "Guided first run and singular/plural texts",
    },
    changes: [
      { kind: "new", gl: "Na primeira execución, despois da benvida, pódese elixir o tamaño da letra e o tema antes do titorial.", es: "En la primera ejecución, tras la bienvenida, se puede elegir el tamaño de la letra y el tema antes del tutorial.", en: "On first run, after the welcome, you can choose the text size and theme before the tutorial." },
      { kind: "better", gl: "O titorial móstrase máis animado: a lista, as ferramentas, os niveis, as descargas e Axustes van cambiando soas.", es: "El tutorial se muestra más animado: la lista, las herramientas, los niveles, las descargas y los Ajustes van cambiando solos.", en: "The tutorial is livelier: the list, tools, levels, downloads and Settings change on their own." },
      { kind: "better", gl: "Os textos con número concordan: «1 ficheiro», «3 ficheiros».", es: "Los textos con número concuerdan: «1 archivo», «3 archivos».", en: "Texts with a number now agree: “1 file”, “3 files”." },
      { kind: "better", gl: "«Ao premer o trasno» ofrece todos os botóns do seu menú.", es: "«Al pulsar el trasno» ofrece todos los botones de su menú.", en: "“When clicking the trasno” offers every button of its menu." },
      { kind: "fixed", gl: "O trasno xa non sae dúas veces á vez no titorial nin na pantalla de «Arrastra os ficheiros aquí».", es: "El trasno ya no sale dos veces a la vez en el tutorial ni en la pantalla de «Arrastra los archivos aquí».", en: "The trasno no longer shows up twice at once in the tutorial or on the drop screen." },
      { kind: "fixed", gl: "Volve o botón de buscar actualizacións en Novidades.", es: "Vuelve el botón de buscar actualizaciones en Novedades.", en: "The check-for-updates button is back in What's new." },
    ],
  },
  {
    version: "0.2.4",
    date: "2026-11-28",
    title: {
      gl: "Titorial renovado e niveis de vídeo máis claros",
      es: "Tutorial renovado y niveles de vídeo más claros",
      en: "Renewed tutorial and clearer video levels",
    },
    changes: [
      { kind: "better", gl: "Titorial máis claro: explica as ferramentas, as descargas e Axustes, e só sae a primeira vez que se abre a app.", es: "Tutorial más claro: explica las herramientas, las descargas y los Ajustes, y solo sale la primera vez que se abre la app.", en: "Clearer tutorial: it covers the tools, downloads and Settings, and only shows the first time the app is opened." },
      { kind: "better", gl: "Os vídeos .ts tamén saen no menú do clic dereito do Explorador.", es: "Los vídeos .ts también salen en el menú de clic derecho del Explorador.", en: ".ts videos now also appear in the Explorer right-click menu." },
      { kind: "better", gl: "Niveis de calidade do vídeo con nomes de uso: WhatsApp, Web e Arquivo.", es: "Niveles de calidad del vídeo con nombres de uso: WhatsApp, Web y Archivo.", en: "Video quality levels named by use: WhatsApp, Web and Archive." },
      { kind: "better", gl: "Mellorada a apariencia xeral.", es: "Mejorada la apariencia general.", en: "Improved overall look." },
    ],
  },
  {
    version: "0.2.3",
    date: "2026-11-26",
    title: {
      gl: "Vídeos .ts e unha letra máis clara",
      es: "Vídeos .ts y una letra más clara",
      en: ".ts video and clearer type",
    },
    changes: [
      { kind: "new", gl: "Vídeos .ts (MPEG-TS), como as gravacións de Ace Stream ou da TDT: abren, convértense e edítanse coma calquera outro vídeo, aínda que estean cortados polo final.", es: "Vídeos .ts (MPEG-TS), como las grabaciones de Ace Stream o de la TDT: se abren, convierten y editan como cualquier otro vídeo, aunque estén cortados por el final.", en: "Video files in .ts (MPEG-TS), such as Ace Stream or digital-TV recordings: they open, convert and edit like any other video, even if they end abruptly." },
      { kind: "better", gl: "Mellorada a apariencia xeral: a letra ten só tres pesos (normal, medio e negra) e os títulos e o texto en negra lense mellor.", es: "Mejorada la apariencia general: la letra tiene solo tres pesos (normal, medio y negrita) y los títulos y el texto en negrita se leen mejor.", en: "Improved overall look: the type has only three weights (regular, medium and bold), so headings and bold text read better." },
    ],
  },
  {
    version: "0.2.2",
    date: "2026-11-22",
    title: {
      gl: "Restaurar imaxes, torrents e ferramentas máis claras",
      es: "Restaurar imágenes, torrents y herramientas más claras",
      en: "Image restoration, torrents and clearer tools",
    },
    changes: [
      { kind: "new", gl: "Restaurar imaxes: corrixe luz, cor, ruído e nitidez con perfís (automático, documento, branco e negro…), con vista previa en directo e «Ver orixinal».", es: "Restaurar imágenes: corrige luz, color, ruido y nitidez con perfiles (automático, documento, blanco y negro…), con vista previa en directo y «Ver original».", en: "Image restoration: fixes light, colour, noise and sharpness with profiles (automatic, document, black and white…), with a live preview and «View original»." },
      { kind: "new", gl: "Descarga de torrents (ligazóns magnet e ficheiros .torrent) nunha pestana propia, co seu botón no menú do trasno.", es: "Descarga de torrents (enlaces magnet y archivos .torrent) en una pestaña propia, con su botón en el menú del trasno.", en: "Torrent downloads (magnet links and .torrent files) in their own tab, with their own button in the trasno menu." },
      { kind: "better", gl: "Transformar xunta xirar e recortar no mesmo panel, nas imaxes e nos PDF.", es: "Transformar junta girar y recortar en el mismo panel, en las imágenes y en los PDF.", en: "Transform brings rotating and cropping together in one panel, for images and PDFs." },
      { kind: "better", gl: "Brillo, contraste, desenfoque e inverter cores pasan a Restaurar.", es: "Brillo, contraste, desenfoque e invertir colores pasan a Restaurar.", en: "Brightness, contrast, blur and invert colours move to Restore." },
      { kind: "better", gl: "Pegar do portapapeis agora vai con Ctrl+V e no buscador.", es: "Pegar del portapapeles ahora va con Ctrl+V y en el buscador.", en: "Paste from the clipboard now works with Ctrl+V and in the search box." },
      { kind: "better", gl: "Novas iconas en Transformar, Extraer e Transcribir.", es: "Nuevos iconos en Transformar, Extraer y Transcribir.", en: "New icons for Transform, Extract and Transcribe." },
      { kind: "new", gl: "Titorial: na primeira execución o trasno dá a benvida e, se queres, explica a app sobre unha copia da súa xanela. Tamén está en Axustes.", es: "Tutorial: en la primera ejecución el trasno da la bienvenida y, si quieres, explica la app sobre una copia de su ventana. También está en Ajustes.", en: "Tutorial: on first launch the trasno welcomes you and, if you want, explains the app on a copy of its window. It is also in Settings." },
      { kind: "better", gl: "As actualizacións instálanse soas (con interruptor en Axustes para apagalas) e o menú do clic dereito ponse ao día con cada versión e idioma.", es: "Las actualizaciones se instalan solas (con interruptor en Ajustes para apagarlas) y el menú del clic derecho se actualiza con cada versión e idioma.", en: "Updates now install on their own (with a switch in Settings to turn them off) and the right-click menu refreshes with each version and language." },
    ],
  },
  {
    version: "0.2.1",
    date: "2026-11-22",
    title: {
      gl: "Transcrición, subtítulos traducidos, quitar fondos e descargas por ligazón",
      es: "Transcripción, subtítulos traducidos, quitar fondos y descargas por enlace",
      en: "Transcription, translated subtitles, background removal and downloads by link",
    },
    changes: [
      { kind: "new", gl: "Transcrición de audio e vídeo a subtítulos e texto.", es: "Transcripción de audio y vídeo a subtítulos y texto.", en: "Audio and video transcription to subtitles and text." },
      { kind: "new", gl: "Quitar o fondo das imaxes, con vista previa en directo.", es: "Quitar el fondo de las imágenes, con vista previa en directo.", en: "Background removal for images, with a live preview." },
      { kind: "new", gl: "Traducir subtítulos a galego, español, catalán e inglés.", es: "Traducir subtítulos a gallego, español, catalán e inglés.", en: "Subtitle translation to Galician, Spanish, Catalan and English." },
      { kind: "new", gl: "Descarga de vídeo e audio por ligazón, tamén de listas.", es: "Descarga de vídeo y audio por enlace, también de listas.", en: "Video and audio download by link, including playlists." },
      { kind: "better", gl: "Extensións opcionais organizadas en Axustes, con descarga e retirada de cada unha.", es: "Extensiones opcionales organizadas en Ajustes, con descarga y retirada de cada una.", en: "Optional extensions organised in Settings, with download and removal of each one." },
      { kind: "better", gl: "Novos accesos no menú do trasno: engadir ficheiros, descargar por ligazón e pegar do portapapeis (ligazóns, rutas e imaxes).", es: "Nuevos accesos en el menú del trasno: añadir archivos, descargar por enlace y pegar del portapapeles (enlaces, rutas e imágenes).", en: "New shortcuts in the trasno menu: add files, download by link and paste from the clipboard (links, paths and images)." },
      { kind: "better", gl: "Mellorado o contraste do texto en toda a aplicación.", es: "Mejorado el contraste del texto en toda la aplicación.", en: "Improved text contrast across the app." },
      { kind: "fixed", gl: "Corrixidos pequenos erros da aplicación.", es: "Corregidos pequeños errores de la aplicación.", en: "Fixed minor bugs across the app." },
    ],
  },
  {
    version: "0.2.0",
    date: "2026-11-21",
    title: {
      gl: "PDF máis completo, novas ferramentas e apariencia renovada",
      es: "PDF más completo, nuevas herramientas y apariencia renovada",
      en: "A more complete PDF toolkit, new tools and a refreshed look",
    },
    changes: [
      { kind: "new", gl: "Engadidas novas ferramentas de PDF: formularios, índice, anexos, tapar zonas, limpar, táboas e Markdown.", es: "Añadidas nuevas herramientas de PDF: formularios, índice, anexos, tapar zonas, limpiar, tablas y Markdown.", en: "Added new PDF tools: forms, outline, attachments, redaction, cleaning, tables and Markdown." },
      { kind: "new", gl: "Engadidas novas ferramentas de imaxe: iconas, dividir, xuntar capturas e redimensionar.", es: "Añadidas nuevas herramientas de imagen: iconos, dividir, juntar capturas y redimensionar.", en: "Added new image tools: icons, split, stitch screenshots and resize." },
      { kind: "new", gl: "Engadidas novas ferramentas de vídeo: cortar silencios, subtítulos, restaurar e extraer fotogramas ou audio.", es: "Añadidas nuevas herramientas de vídeo: cortar silencios, subtítulos, restaurar y extraer fotogramas o audio.", en: "Added new video tools: cut silences, subtitles, restore and extract frames or audio." },
      { kind: "new", gl: "Etiquetas de música e igualar volume en audio.", es: "Etiquetas de música e igualar volumen en audio.", en: "Music tags and volume matching for audio." },
      { kind: "new", gl: "Conversión de vídeo a GIF e WebP animado.", es: "Conversión de vídeo a GIF y WebP animado.", en: "Video conversion to GIF and animated WebP." },
      { kind: "better", gl: "Mellorada a apariencia xeral da aplicación.", es: "Mejorada la apariencia general de la aplicación.", en: "Improved the overall look of the app." },
      { kind: "better", gl: "Mellorados os controis de zoom con touchpad e rato.", es: "Mejorados los controles de zoom con touchpad y ratón.", en: "Improved zoom controls for touchpad and mouse." },
      { kind: "better", gl: "Explicacións e nomes das funcións máis claros.", es: "Explicaciones y nombres de las funciones más claros.", en: "Clearer explanations and function names." },
      { kind: "fixed", gl: "Corrixidos pequenos erros da aplicación.", es: "Corregidos pequeños errores de la aplicación.", en: "Fixed minor bugs across the app." },
    ],
  },
  {
    version: "0.1.5",
    date: "2026-11-07",
    title: { gl: "Novo deseño, trasno axente e compatibilidade con Office", es: "Nuevo diseño, trasno agente y compatibilidad con Office", en: "New design, trasno agent and Office support" },
    changes: [
      { kind: "new", gl: "Novo deseño da aplicación.", es: "Nuevo diseño de la aplicación.", en: "New app design." },
      { kind: "new", gl: "O trasno como axente: comentarios, menú radial, historial e cola de procesos.", es: "El trasno como agente: comentarios, menú radial, historial y cola de procesos.", en: "The trasno as an agent: comments, radial menu, history and process queue." },
      { kind: "new", gl: "Compatibilidade con documentos de Office.", es: "Compatibilidad con documentos de Office.", en: "Support for Office documents." },
      { kind: "new", gl: "Novos formatos de imaxe: AVIF, JPEG 2000, JPEG XL e HEIC.", es: "Nuevos formatos de imagen: AVIF, JPEG 2000, JPEG XL y HEIC.", en: "New image formats: AVIF, JPEG 2000, JPEG XL and HEIC." },
      { kind: "new", gl: "Compresión con perdas en PNG e compresión de GIF.", es: "Compresión con pérdidas en PNG y compresión de GIF.", en: "Lossy PNG compression and GIF compression." },
      { kind: "new", gl: "Anotación e conversión de GIF animados.", es: "Anotación y conversión de GIF animados.", en: "Annotation and conversion of animated GIFs." },
      { kind: "better", gl: "Recoñecemento de texto en imaxes máis preciso.", es: "Reconocimiento de texto en imágenes más preciso.", en: "More accurate text recognition in images." },
      { kind: "better", gl: "Visor de PDF máis fluído.", es: "Visor de PDF más fluido.", en: "Smoother PDF viewer." },
      { kind: "better", gl: "Mellorada a apariencia xeral e a adaptación a xanelas estreitas.", es: "Mejorada la apariencia general y la adaptación a ventanas estrechas.", en: "Improved the overall look and the layout on narrow windows." },
      { kind: "fixed", gl: "Corrixidos pequenos erros da aplicación.", es: "Corregidos pequeños errores de la aplicación.", en: "Fixed minor bugs across the app." },
    ],
  },
  {
    version: "0.1.4",
    date: "2026-11-02",
    title: { gl: "Texto das imaxes, anotacións e máis información", es: "Texto de las imágenes, anotaciones y más información", en: "Image text, annotations and richer file info" },
    changes: [
      { kind: "new", gl: "Recoñecemento de texto en imaxes.", es: "Reconocimiento de texto en imágenes.", en: "Text recognition in images." },
      { kind: "new", gl: "Anotación de imaxes e textos en PDF.", es: "Anotación de imágenes y textos en PDF.", en: "Image annotation and text in PDFs." },
      { kind: "new", gl: "Selector de cor con conta-gotas.", es: "Selector de color con cuentagotas.", en: "Colour picker with an eyedropper." },
      { kind: "new", gl: "Información de ficheiro máis completa.", es: "Información de archivo más completa.", en: "Fuller file information." },
      { kind: "better", gl: "Cada ficheiro lembra os seus axustes.", es: "Cada archivo recuerda sus ajustes.", en: "Each file remembers its own settings." },
      { kind: "better", gl: "Mellorados o historial e o visor de vídeo.", es: "Mejorados el historial y el visor de vídeo.", en: "Improved history and video viewer." },
      { kind: "fixed", gl: "Corrixidos pequenos erros da aplicación.", es: "Corregidos pequeños errores de la aplicación.", en: "Fixed minor bugs across the app." },
    ],
  },
  {
    version: "0.1.3",
    date: "2026-11-02",
    title: { gl: "Instalar FFmpeg e MKVToolNix desde a app", es: "Instalar FFmpeg y MKVToolNix desde la app", en: "Install FFmpeg and MKVToolNix from the app" },
    changes: [
      { kind: "new", gl: "Descarga e instalación de FFmpeg e MKVToolNix desde a aplicación, con comprobación de integridade.", es: "Descarga e instalación de FFmpeg y MKVToolNix desde la aplicación, con comprobación de integridad.", en: "Download and install FFmpeg and MKVToolNix from the app, with an integrity check." },
      { kind: "better", gl: "O historial garda os ficheiros de saída dos traballos.", es: "El historial guarda los archivos de salida de los trabajos.", en: "History keeps the output files of each job." },
      { kind: "fixed", gl: "Corrixidos pequenos erros da aplicación.", es: "Corregidos pequeños errores de la aplicación.", en: "Fixed minor bugs across the app." },
    ],
  },
  {
    version: "0.1.2",
    date: "2026-11-01",
    title: { gl: "Converter e comprimir xuntos", es: "Convertir y comprimir juntos", en: "Convert and compress together" },
    changes: [
      { kind: "new", gl: "Converter e comprimir vídeo no mesmo menú.", es: "Convertir y comprimir vídeo en el mismo menú.", en: "Convert and compress video in the same menu." },
      { kind: "new", gl: "Privacidade, termos de uso e licenza en Sobre o trasno.", es: "Privacidad, términos de uso y licencia en Sobre el trasno.", en: "Privacy, terms of use and licence in About the trasno." },
      { kind: "better", gl: "Perfís máis claros: calquera cambio pasa a «Personalizado».", es: "Perfiles más claros: cualquier cambio pasa a «Personalizado».", en: "Clearer profiles: any change switches to “Custom”." },
      { kind: "better", gl: "Desfacer, refacer e restablecer máis accesibles.", es: "Deshacer, rehacer y restablecer más accesibles.", en: "Undo, redo and reset are easier to reach." },
      { kind: "fixed", gl: "Corrixido un erro ao converter AVI de miniDV.", es: "Corregido un error al convertir AVI de miniDV.", en: "Fixed an error when converting miniDV AVI files." },
      { kind: "fixed", gl: "Corrixidos pequenos erros da aplicación.", es: "Corregidos pequeños errores de la aplicación.", en: "Fixed minor bugs across the app." },
    ],
  },
  {
    version: "0.1.1",
    date: "2026-11-01",
    title: { gl: "Paneis e pistas", es: "Paneles y pistas", en: "Panels and tracks" },
    changes: [
      { kind: "new", gl: "Paneis laterais redimensionables e pregables.", es: "Paneles laterales redimensionables y plegables.", en: "Resizable, collapsible side panels." },
      { kind: "new", gl: "Selección de pistas de vídeo, audio e subtítulos no visor.", es: "Selección de pistas de vídeo, audio y subtítulos en el visor.", en: "Video, audio and subtitle track selection in the viewer." },
      { kind: "better", gl: "Panel do visor 3D redeseñado.", es: "Panel del visor 3D rediseñado.", en: "Redesigned 3D viewer panel." },
      { kind: "fixed", gl: "Corrixidos pequenos erros da aplicación.", es: "Corregidos pequeños errores de la aplicación.", en: "Fixed minor bugs across the app." },
    ],
  },
  {
    version: "0.1.0",
    date: "2026-11-01",
    title: { gl: "Primeira versión", es: "Primera versión", en: "First version" },
    changes: [
      { kind: "new", gl: "Converter, comprimir, editar e unir imaxes, audio, vídeo e PDF.", es: "Convertir, comprimir, editar y unir imágenes, audio, vídeo y PDF.", en: "Convert, compress, edit and merge images, audio, video and PDF." },
      { kind: "new", gl: "Perfís de saída para vídeo.", es: "Perfiles de salida para vídeo.", en: "Output profiles for video." },
      { kind: "new", gl: "Menú do clic dereito no Explorador.", es: "Menú de clic derecho en el Explorador.", en: "Explorer right-click menu." },
      { kind: "new", gl: "Xestor de procesos con historial.", es: "Gestor de procesos con historial.", en: "Process manager with history." },
      { kind: "new", gl: "Edición de pistas de MKV.", es: "Edición de pistas de MKV.", en: "MKV track editing." },
      { kind: "new", gl: "Onda de son e efectos de audio.", es: "Onda de sonido y efectos de audio.", en: "Waveform and audio effects." },
      { kind: "new", gl: "Atallos de teclado configurables e buscador de accións.", es: "Atajos de teclado configurables y buscador de acciones.", en: "Configurable keyboard shortcuts and action search." },
      { kind: "better", gl: "Visor de PDF con busca, texto seleccionable e ligazóns.", es: "Visor de PDF con búsqueda, texto seleccionable y enlaces.", en: "PDF viewer with search, selectable text and links." },
      { kind: "better", gl: "Reprodución fluída de vídeos AVI e MKV.", es: "Reproducción fluida de vídeos AVI y MKV.", en: "Smooth playback of AVI and MKV videos." },
      { kind: "better", gl: "Axuda «i» en cada axuste.", es: "Ayuda «i» en cada ajuste.", en: "An “i” help button on every setting." },
    ],
  },
];
