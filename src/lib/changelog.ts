// Rexistro de cambios que se ve na app (Novidades) e que se usa como texto de cada release en GitHub. Cada versión nova engádese arriba.
// Escríbese en galego, castelán e inglés porque se le tal cal, sen pasar polo dicionario.
// Criterio (comproba `npm run check:copy`): unha liña por función, de ata 90 caracteres, que di QUE se pode facer e non COMO;
// sen listas longas de formatos nin exemplos; máximo 6 liñas por versión. Os arranxos pequenos agrúpanse
// nunha soa liña («Corrixidos pequenos erros.»). Se unha liña precisa máis, é demasiado específica.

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
    version: "0.5.6",
    date: "2027-01-02",
    title: { gl: "Discos de datos con fotos, sen estragos", es: "Discos de datos con fotos, sin estropicios", en: "Photo data discs, without damage" },
    changes: [
      { kind: "new", gl: "Copiar os ficheiros dun disco a un cartafol, coa mesma estrutura e orde.", es: "Copiar los archivos de un disco a una carpeta, con la misma estructura y orden.", en: "Copy a disc's files to a folder, with the same structure and order." },
      { kind: "better", gl: "Di que ficheiros quedaron estragados e cantos sectores non se leron.", es: "Dice qué archivos quedaron dañados y cuántos sectores no se leyeron.", en: "It lists which files came out damaged and how many sectors were unreadable." },
      { kind: "fixed", gl: "As fotos entran na lista na orde do disco («IMG_2» antes ca «IMG_10»).", es: "Las fotos entran en la lista en el orden del disco («IMG_2» antes que «IMG_10»).", en: "Photos enter the list in disc order (“IMG_2” before “IMG_10”)." },
      { kind: "better", gl: "O que non se le reléese con calma e coa unidade máis lenta antes de darse por perdido.", es: "Lo que no se lee se relee con calma y con la unidad más lenta antes de darlo por perdido.", en: "Unreadable data is re-read calmly at a slower drive speed before it is given up." },
      { kind: "better", gl: "Os vídeos do DVD compróbanse antes de entregalos; avisos do disco en impersoal.", es: "Los vídeos del DVD se comprueban antes de entregarlos; avisos del disco en impersonal.", en: "DVD videos are checked before delivery; disc notices are impersonal." },
    ],
  },
  {
    version: "0.5.5",
    date: "2027-01-01",
    title: { gl: "Discos: copia que non se rende", es: "Discos: copia que no se rinde", en: "Discs: copying that doesn't give up" },
    changes: [
      { kind: "fixed", gl: "A copia a ISO xa non aborta con «zonas protexidas»: copia o que se le e avisa.", es: "La copia a ISO ya no aborta con «zonas protegidas»: copia lo que se lee y avisa.", en: "ISO copy no longer aborts on “protected areas”: it copies what it can and warns." },
      { kind: "new", gl: "Nome cambiable para a copia e para cada título dun DVD.", es: "Nombre cambiable para la copia y para cada título de un DVD.", en: "Editable name for the copy and for each DVD title." },
      { kind: "new", gl: "Un disco de datos lista os seus ficheiros para elixir cales engadir.", es: "Un disco de datos lista sus archivos para elegir cuáles añadir.", en: "A data disc lists its files so you pick which to add." },
      { kind: "new", gl: "O aviso de protección ten «Descargar VLC»: con VLC a copia úsao soa.", es: "El aviso de protección tiene «Descargar VLC»: con VLC la copia lo usa sola.", en: "The protection notice has “Download VLC”: with VLC, copying uses it on its own." },
    ],
  },
  {
    version: "0.5.4",
    date: "2026-12-31",
    title: { gl: "Copiar discos con máis seguranza", es: "Copiar discos con más seguridad", en: "Safer disc copying" },
    changes: [
      { kind: "fixed", gl: "Un DVD gravado en casa xa non sae como «protexido»: só o é se está cifrado de verdade.", es: "Un DVD grabado en casa ya no sale como «protegido»: solo lo es si está cifrado de verdad.", en: "A home-burned DVD no longer shows as “protected”: only if it is really encrypted." },
      { kind: "fixed", gl: "Un negro ou unha pausa no medio xa non corta a copia: sae o título enteiro.", es: "Un negro o una pausa en medio ya no corta la copia: sale el título entero.", en: "A black stretch or pause in the middle no longer cuts the copy: the whole title comes out." },
      { kind: "better", gl: "Os DVD saen en MP4 por defecto, xa convertidos e listos para ver.", es: "Los DVD salen en MP4 por defecto, ya convertidos y listos para ver.", en: "DVDs come out as MP4 by default, already converted and ready to play." },
      { kind: "better", gl: "Nun disco cifrado téntase sempre e úsase libdvdcss se está (tamén a de VLC).", es: "En un disco cifrado se intenta siempre y se usa libdvdcss si está (también la de VLC).", en: "An encrypted disc is always tried, using libdvdcss if found (VLC's too)." },
      { kind: "new", gl: "Nun disco de datos pódense engadir á lista os ficheiros que leva.", es: "En un disco de datos se pueden añadir a la lista los archivos que lleva.", en: "On a data disc you can add its files to the list." },
      { kind: "better", gl: "Un lote pódese despregar en Procesos para ver cada ficheiro e o seu resultado.", es: "Un lote se puede desplegar en Procesos para ver cada archivo y su resultado.", en: "A batch can be expanded in Processes to see each file and its result." },
    ],
  },
  {
    version: "0.5.3",
    date: "2026-12-30",
    title: { gl: "Descargas por ligazón máis rápidas", es: "Descargas por enlace más rápidas", en: "Faster link downloads" },
    changes: [
      { kind: "better", gl: "Os vídeos por anacos (VK, HLS, DASH) baixan varios anacos á vez, moito máis rápido.", es: "Los vídeos por trozos (VK, HLS, DASH) bajan varios trozos a la vez, mucho más rápido.", en: "Chunked videos (VK, HLS, DASH) download several chunks at once, much faster." },
      { kind: "fixed", gl: "«Orixinal» baixa a calidade que di a lista, a mesma que elixila á man.", es: "«Orixinal» baja la calidad que dice la lista, la misma que elegirla a mano.", en: "“Original” downloads the quality the list shows, same as picking it by hand." },
    ],
  },
  {
    version: "0.5.2",
    date: "2026-12-29",
    title: { gl: "Discos na xanela de descargas", es: "Discos en la ventana de descargas", en: "Discs in the downloads window" },
    changes: [
      { kind: "better", gl: "Copiar un disco é a terceira pestana de Descargar, con Ligazóns e Torrents.", es: "Copiar un disco es la tercera pestaña de Descargar, con Enlaces y Torrents.", en: "Copy a disc is the third tab of Download, next to Links and Torrents." },
      { kind: "better", gl: "Menú do trasno: o comentario pasa ao círculo interior e sae Engadir ficheiros.", es: "Menú del trasno: el comentario pasa al círculo interior y sale Añadir archivos.", en: "Trasno menu: the comment moves to the inner ring and Add files is gone." },
    ],
  },
  {
    version: "0.5.1",
    date: "2026-12-29",
    title: { gl: "Discos, lotes e lista de ficheiros", es: "Discos, lotes y lista de archivos", en: "Discs, batches and file list" },
    changes: [
      { kind: "new", gl: "Copiar un disco: CD de audio, DVD e discos de datos a ficheiros dixitais.", es: "Copiar un disco: CD de audio, DVD y discos de datos a archivos digitales.", en: "Copy a disc: audio CDs, DVDs and data discs to digital files." },
      { kind: "new", gl: "Os lotes saen nos procesos e deixan elixir o nome dos resultados.", es: "Los lotes salen en los procesos y dejan elegir el nombre de los resultados.", en: "Batches show in Processes and let you choose the output names." },
      { kind: "better", gl: "As caixas da lista só aparecen ao seleccionar varios ficheiros.", es: "Las casillas de la lista solo aparecen al seleccionar varios archivos.", en: "List checkboxes only show when you select several files." },
      { kind: "better", gl: "Os perfís de vídeo usan a GPU e lembran o último que escolliches.", es: "Los perfiles de vídeo usan la GPU y recuerdan el último que elegiste.", en: "Video profiles use the GPU and remember the last one you picked." },
      { kind: "better", gl: "Escribir texto en PDF vai todo en Marcas, vendo o resultado no visor.", es: "Escribir texto en PDF va todo en Marcas, viendo el resultado en el visor.", en: "Writing text in PDFs is all in Marks, with a live view." },
      { kind: "fixed", gl: "Quitar un ficheiro da lista solta o disco ou USB para poder expulsalo.", es: "Quitar un archivo de la lista suelta el disco o USB para poder expulsarlo.", en: "Removing a file from the list frees its disc or USB drive to eject." },
    ],
  },
  {
    version: "0.4.3",
    date: "2026-12-24",
    title: { gl: "Instalador en galego e arranxos", es: "Instalador en gallego y arreglos", en: "Galician installer and fixes" },
    changes: [
      { kind: "new", gl: "O instalador ofrece galego, castelán e inglés; a app ábrese no que escollas.", es: "El instalador ofrece gallego, castellano e inglés; la app se abre en el que elijas.", en: "The installer offers Galician, Spanish and English; the app opens in your pick." },
      { kind: "new", gl: "O avance do traballo vese na icona da barra de tarefas.", es: "El avance del trabajo se ve en el icono de la barra de tareas.", en: "Progress shows on the taskbar icon." },
      { kind: "new", gl: "Moverse polos menús premendo e arrastrando co botón central do rato.", es: "Moverse por los menús pulsando y arrastrando con el botón central del ratón.", en: "Scroll menus by holding and dragging the middle mouse button." },
      { kind: "fixed", gl: "FFmpeg instalado coa app aberta xa se recoñece, e o aviso pódese pechar.", es: "FFmpeg instalado con la app abierta ya se reconoce, y el aviso se puede cerrar.", en: "FFmpeg installed while the app is open is now found, and its notice can be closed." },
      { kind: "better", gl: "O aviso dos vídeos que se ven nunha copia é máis curto e pódese pechar.", es: "El aviso de los vídeos que se ven en una copia es más corto y se puede cerrar.", en: "The notice for videos shown as a copy is shorter and can be closed." },
    ],
  },
  {
    version: "0.4.2",
    date: "2026-12-20",
    title: { gl: "Zoom 3D sen conxelar", es: "Zoom 3D sin congelarse", en: "Smooth 3D zoom" },
    changes: [
      { kind: "fixed", gl: "O zoom do visor 3D vese ao momento, sen esperar a outro clic.", es: "El zoom del visor 3D se ve al momento, sin esperar a otro clic.", en: "3D viewer zoom shows instantly, with no need for another click." },
    ],
  },
  {
    version: "0.4.1",
    date: "2026-12-15",
    title: {
      gl: "Editar texto de PDF de verdade",
      es: "Editar texto de PDF de verdad",
      en: "Real PDF text editing",
    },
    changes: [
      { kind: "better", gl: "O texto do PDF cámbiase por dentro, coa súa letra, tamaño e cor.", es: "El texto del PDF se cambia por dentro, con su letra, tamaño y color.", en: "PDF text is changed inside the page, keeping its font, size and colour." },
      { kind: "better", gl: "Icona nova para Editar texto.", es: "Icono nuevo para Editar texto.", en: "New icon for Edit text." },
    ],
  },
  {
    version: "0.4.0",
    date: "2026-12-15",
    title: {
      gl: "Editar PDF, SVG, Office e audiolibros",
      es: "Editar PDF, SVG, Office y audiolibros",
      en: "PDF editing, SVG, Office and audiobooks",
    },
    changes: [
      { kind: "new", gl: "Editar o texto dun PDF directamente, tamén en dixitalizacións.", es: "Editar el texto de un PDF directamente, también en digitalizaciones.", en: "Edit the text of a PDF directly, scans included." },
      { kind: "new", gl: "Converter SVG a imaxe, co fondo que elixas.", es: "Convertir SVG a imagen, con el fondo que elijas.", en: "Convert SVG to an image, with the background you choose." },
      { kind: "new", gl: "Sacar o texto de documentos Word, Excel e PowerPoint, tamén na web.", es: "Sacar el texto de documentos Word, Excel y PowerPoint, también en la web.", en: "Get the text out of Word, Excel and PowerPoint files, on the web too." },
      { kind: "new", gl: "Audiolibros con capítulos ao unir audios.", es: "Audiolibros con capítulos al unir audios.", en: "Audiobooks with chapters when joining audio." },
    ],
  },
  {
    version: "0.3.1",
    date: "2026-12-15",
    title: {
      gl: "Arranxos en libros e cómics",
      es: "Arreglos en libros y cómics",
      en: "Fixes for books and comics",
    },
    changes: [
      { kind: "fixed", gl: "Corrixidos erros no visor e na conversión de libros e cómics.", es: "Corregidos errores en el visor y en la conversión de libros y cómics.", en: "Fixed errors in the viewer and in converting books and comics." },
      { kind: "better", gl: "Máis fiable a unión de vídeos recodificando.", es: "Más fiable la unión de vídeos recodificando.", en: "More reliable video joining with re-encoding." },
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
      { kind: "new", gl: "Compatibilidade con libros electrónicos (EPUB, FB2) e cómics (CBZ).", es: "Compatibilidad con libros electrónicos (EPUB, FB2) y cómics (CBZ).", en: "Support for e-books (EPUB, FB2) and comics (CBZ)." },
      { kind: "new", gl: "Os fluxos de vídeo poden unir vídeos e limitar o tamaño do resultado.", es: "Los flujos de vídeo pueden unir vídeos y limitar el tamaño del resultado.", en: "Video flows can join videos and limit the size of the result." },
      { kind: "better", gl: "Termos de uso e privacidade máis claros.", es: "Términos de uso y privacidad más claros.", en: "Clearer terms of use and privacy policy." },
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
      { kind: "new", gl: "Metadatos de PDF: ver e editar título, autoría, idioma e máis.", es: "Metadatos de PDF: ver y editar título, autoría, idioma y más.", en: "PDF metadata: view and edit title, author, language and more." },
      { kind: "better", gl: "Información do PDF máis completa.", es: "Información del PDF más completa.", en: "More complete PDF information." },
    ],
  },
  {
    version: "0.2.8",
    date: "2026-12-14",
    title: {
      gl: "Explicacións máis claras e lotes por tipo",
      es: "Explicaciones más claras y lotes por tipo",
      en: "Clearer explanations and batches by type",
    },
    changes: [
      { kind: "better", gl: "Explicacións máis claras ao comprimir vídeo e nos fluxos.", es: "Explicaciones más claras al comprimir vídeo y en los flujos.", en: "Clearer explanations when compressing video and in flows." },
      { kind: "better", gl: "Lotes de imaxes e vídeos con axustes separados.", es: "Lotes de imágenes y vídeos con ajustes separados.", en: "Separate settings for image and video batches." },
      { kind: "better", gl: "Buscar e instalar actualizacións son pasos separados.", es: "Buscar e instalar actualizaciones son pasos separados.", en: "Checking for and installing updates are separate steps." },
    ],
  },
  {
    version: "0.2.7",
    date: "2026-12-13",
    title: {
      gl: "Fluxos, cola de procesos e cartafol vixiado",
      es: "Flujos, cola de procesos y carpeta vigilada",
      en: "Flows, process queue and watched folder",
    },
    changes: [
      { kind: "new", gl: "Fluxos: varios pasos seguidos sobre imaxes e vídeos.", es: "Flujos: varios pasos seguidos sobre imágenes y vídeos.", en: "Flows: several steps in a row on images and videos." },
      { kind: "new", gl: "Cartafol vixiado: os ficheiros novos pasan por un fluxo automaticamente.", es: "Carpeta vigilada: los archivos nuevos pasan por un flujo automáticamente.", en: "Watched folder: new files go through a flow automatically." },
      { kind: "new", gl: "Máis opcións ao comprimir vídeo, con aceleración por GPU.", es: "Más opciones al comprimir vídeo, con aceleración por GPU.", en: "More options when compressing video, with GPU acceleration." },
      { kind: "new", gl: "Cola de procesos con control da orde dos traballos.", es: "Cola de procesos con control del orden de los trabajos.", en: "Process queue with control over job order." },
      { kind: "new", gl: "Comparar o orixinal co resultado ao comprimir e restaurar.", es: "Comparar el original con el resultado al comprimir y restaurar.", en: "Compare the original with the result when compressing and restoring." },
      { kind: "new", gl: "Transcribir pode traducir os subtítulos.", es: "Transcribir puede traducir los subtítulos.", en: "Transcribe can translate the subtitles." },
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
      { kind: "new", gl: "Ampliación en píxeles nítidos no visor de imaxes.", es: "Ampliación en píxeles nítidos en el visor de imágenes.", en: "Sharp-pixel zoom in the image viewer." },
      { kind: "better", gl: "Menú do Explorador máis fiable.", es: "Menú del Explorador más fiable.", en: "More reliable Explorer menu." },
    ],
  },
  {
    version: "0.2.5",
    date: "2026-11-28",
    title: {
      gl: "Primeira execución guiada",
      es: "Primera ejecución guiada",
      en: "Guided first run",
    },
    changes: [
      { kind: "new", gl: "Axustes iniciais (tamaño da letra e tema) na primeira execución.", es: "Ajustes iniciales (tamaño de letra y tema) en la primera ejecución.", en: "Initial settings (text size and theme) on first run." },
      { kind: "better", gl: "Titorial máis animado.", es: "Tutorial más animado.", en: "More lively tutorial." },
      { kind: "better", gl: "Textos con número correctos en singular e plural.", es: "Textos con número correctos en singular y plural.", en: "Correct singular and plural in texts with numbers." },
      { kind: "better", gl: "Menú do trasno máis completo.", es: "Menú del trasno más completo.", en: "More complete trasno menu." },
      { kind: "fixed", gl: "Corrixidos pequenos erros.", es: "Corregidos pequeños errores.", en: "Fixed minor bugs." },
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
      { kind: "better", gl: "Titorial máis claro, que só sae a primeira vez.", es: "Tutorial más claro, que solo sale la primera vez.", en: "Clearer tutorial, shown only the first time." },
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
      en: "TS videos and clearer text",
    },
    changes: [
      { kind: "new", gl: "Compatibilidade con vídeos .ts (gravacións de TDT ou Ace Stream).", es: "Compatibilidad con vídeos .ts (grabaciones de TDT o Ace Stream).", en: "Support for .ts videos (TV or Ace Stream recordings)." },
      { kind: "better", gl: "Letra máis clara en toda a aplicación.", es: "Letra más clara en toda la aplicación.", en: "Clearer text throughout the app." },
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
      { kind: "new", gl: "Restaurar imaxes: luz, cor, ruído e nitidez.", es: "Restaurar imágenes: luz, color, ruido y nitidez.", en: "Image restoration: light, color, noise and sharpness." },
      { kind: "new", gl: "Descarga de torrents nunha pestana propia.", es: "Descarga de torrents en una pestaña propia.", en: "Torrent downloads in their own tab." },
      { kind: "better", gl: "Transformar xunta xirar e recortar.", es: "Transformar reúne girar y recortar.", en: "Transform combines rotating and cropping." },
      { kind: "better", gl: "Titorial na primeira execución, tamén en Axustes.", es: "Tutorial en la primera ejecución, también en Ajustes.", en: "Tutorial on first run, also in Settings." },
      { kind: "better", gl: "Actualizacións automáticas, con interruptor en Axustes.", es: "Actualizaciones automáticas, con interruptor en Ajustes.", en: "Automatic updates, with a switch in Settings." },
      { kind: "better", gl: "Pegar do portapapeis con Ctrl+V.", es: "Pegar del portapapeles con Ctrl+V.", en: "Paste from the clipboard with Ctrl+V." },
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
