# Ferramentas da aplicación

Lista de todo o que fai Arquivos do Trasno, por tipo de ficheiro (cada pestana do panel da dereita). Mantense ao día con cada versión: se engades ou cambias unha ferramenta, actualiza esta páxina (e `src/lib/components/Tools.svelte`, onde se definen as pestanas).

Un resultado sempre é un ficheiro novo: o orixinal non se modifica. As extensións marcadas con ⬇ non van incluídas: descárganse só se se piden (Axustes → Extensións) e traballan no propio equipo.

## Imaxes (PNG, JPG, WebP, GIF, BMP, ICO, TIFF, AVIF, HEIC…)

| Pestana | Que fai |
|---|---|
| Converter | Cambiar de formato; calidade, sen perdas, ancho ou lado máximo, fondo para a transparencia, metadatos e GPS. |
| Comprimir | Reducir o peso por nivel de calidade ou ata un tamaño máximo; estimación do tamaño. |
| Editar | Recortar (proporcións), xirar e espellar, brillo, contraste, desenfoque, branco e negro e inverter cores. |
| Restaurar | Sen IA xerativa: luz, cor, ruído e nitidez. Perfís (Automático, Máis luz, Documento, Branco e negro, Menos ruído, Máis nitidez, Personalizado) e axustes de niveis automáticos (estiran a luz sen converter en día unha escena de noite), equilibrio de cor, brillo, contraste, sombras, saturación, ruído, nitidez, desenfoque e inverter cores. Os perfís son botóns con icona e fixan tamén o tipo (cor, documento, branco e negro). O visor amosa o resultado en directo; «Ver orixinal» (premido) compara. Imaxes soas ou en lote. |
| Quitar fondo ⬇ | Recoñece o obxecto principal e quita o resto. «Previsualizar» (botón pequeno sobre o verde) analiza a imaxe e o visor amosa o resultado en directo, co fondo elixido (transparente, branco, negro, gris ou personalizado) e axustes de recorte, suavidade e detalle das beiras. PNG, WebP ou JPG. |
| Redimensionar | Por porcentaxe ou píxeles (tamaños con nome), manter proporción, recortar polo centro ou estirar; imaxes soas ou en lote. |
| Dividir | Cortar en partes iguais (columnas × filas) dentro dunha zona; plantillas de carrusel e cuadrícula. |
| Anotar | Lapis, marcador, liñas, frechas, figuras e texto, con cor, groso e recheo; tamén en GIF animados. |
| Iconas | Paquete de iconas (ICO, ICNS, web e PNG) desde unha imaxe. |
| Recoñecer texto (OCR) | Ler o texto dunha imaxe (Tesseract; idiomas descargables) para seleccionalo e copialo. |
| Información | Datos do ficheiro, metadatos e EXIF. |

Varias imaxes xuntas: Converter, Comprimir, Restaurar, Redimensionar, Unir (nun PDF) e Xuntar (capturas de desprazamento con cabeceira e pé fixos, solapamento e «Quitar tramos repetidos»).

## Vídeo

Formatos de entrada: MP4, MKV, MOV, AVI, WebM, FLV, WMV, MPG/MPEG, GIF e TS (MPEG-TS: gravacións de Ace Stream, IPTV ou TDT, mesmo cortadas polo final). O `.ts` só se ofrece como orixe, non como destino. No menú do clic dereito do Explorador sae só nos `.ts` que son vídeo (os que Windows lé con duración ou ancho de imaxe), non nos de código TypeScript.

| Pestana | Que fai |
|---|---|
| Converter | A MP4 con perfís de saída (Universal, Mini DV, YouTube, móbil e os propios) ou a outro formato; GIF e WebP animado. Cada perfil leva códec (H.264, H.265 ou AV1), velocidade (rápida, equilibrada, lenta) e codificador: o procesador ou, se o equipo a ten, a GPU (NVIDIA NVENC, Intel Quick Sync, AMD AMF; só se amosan as que funcionan). En «Por bitrate», dúas pasadas (procesador con H.264 ou H.265); o tamaño máximo usa dúas pasadas onde se pode. A calidade (CRF) é a mesma escala en todos os códecs. |
| Editar | Cortar, velocidade, esvaecer, volume. |
| Son | Axustes (volume, igualar volume, quitar ruído, graves e agudos, eco, dar volta ao son, quitar son) e Silencios (cortar pausas). |
| Restaurar | Estabilizar, quitar ruído, nitidez, desentrelazar, parpadeo e cor; «Ver orixinal» para comparar. |
| Transcribir ⬇ | Voz a texto con whisper.cpp: subtítulos SRT ou VTT, ou texto; idioma, tres calidades e traducir a voz (só ao inglés: é o que fai Whisper). Ademais, «Traducir os subtítulos a» (galego, español, English, català) encadea a transcrición coa tradución automática (Opus-MT) nun só paso e deixa dous ficheiros: o orixinal e o traducido (`-gl`, `-es`…). |
| Subtítulos | Incrustar, queimar na imaxe ou extraer a ficheiro. |
| Pistas | (Só MKV, WebM) Quitar, reordenar e renomear pistas con MKVToolNix. |
| Extraer | Un fotograma (por instante ou o do visor) como imaxe, ou o audio. |
| Información | Datos técnicos, capítulos e datos en bruto. |

Varios vídeos xuntos: Converter, Unir e Pistas.

## Audio

Converter, Editar (cortar, velocidade, esvaecer, volume), Son (axustes e silencios), **Transcribir ⬇**, Pistas (MKA, MKV), **Capítulos** (só nos ficheiros que os teñen: audiolibros M4B, M4A, MP3…), Etiquetas (música: título, artista, álbum, portada…) e Información. Varios audios xuntos: Converter, Unir e Pistas.

- **Capítulos**: lista cada capítulo co seu nome e duración; sácanse os marcados a ficheiros aparte (`NN - Título`) no cartafol «<nome>-capitulos», copiando o son (sen perdas, case ao instante; un M4B sae como M4A) ou en MP3. Non pisa nada.
- **Audiolibro con varios audios** (Unir → «Facer un audiolibro»): xunta os audios, na orde da lista, nun M4B con **un capítulo por ficheiro** (co seu título ou, se non o ten, o nome do ficheiro), título e autoría opcionais e calidade AAC (48, 64 ou 128 kb/s). Recodifica a AAC; conserva a portada do primeiro, se a ten.

## PDF

| Pestana | Modos |
|---|---|
| Converter | Formatos (PNG, JPG, TXT, Markdown e Office se hai) e Táboas (CSV). |
| Páxinas | Ordenar, Extraer e Dividir. |
| Xirar e recortar | Xirar páxinas e Recortar márxenes. |
| Completar | Formulario (encher e aplanar), Índice (marcadores) e Anexos. |
| Editar texto | Premer un texto do PDF (ou arrastrar unha zona) e escribir o novo: cámbiase dentro da páxina, no propio fluxo de contido, coa letra, o tamaño e a cor do orixinal (ou outros), sen tapar nada nin poñer texto por riba. O panel di que letra se usa e avisa das letras que non se poden escribir. Funciona tamén en páxinas xiradas; nas dixitalizacións (sen texto) a zona márcase á man e vai por riba cun fondo. Proceso en `docs/edicion-pdf.md`. |
| Marcas | Un selector escolle: Texto (engadir texto novo con clic sobre a páxina e escribir en directo no visor, como as anotacións das imaxes), Marca de auga, Números de páxina e Firma / imaxe. Editar texto queda só para cambiar o texto que xa hai no PDF. |
| Comprimir e reparar | Comprimir (nivel e tamaño das imaxes) e Reparar. |
| Seguridade | Protexer, Desbloquear, Limpar (metadatos, scripts, anexos, ligazóns, comentarios) e Tapar (zonas ou datos buscados: correos, teléfonos, IBAN e DNI; elimínase o contido de verdade). |
| Recoñecer texto (OCR) | Facer pesquisable un PDF escaneado. |
| Metadatos | Ler e editar os datos do PDF nun ficheiro novo: Documento (título, autoría, asunto, palabras clave, creado con, convertido con), Idioma do catálogo e XMP (título, autoría, descrición, palabras clave e idioma; o que escriben Canva, Word ou Acrobat e que pode non coincidir co do documento). Só se tocan os campos que cambias; «Copiar do documento» iguala o XMP. |
| Información | Datos do ficheiro; o Resumo leva título e idioma e a vista Avanzada o XMP completo. |

Varios PDF xuntos: Unir.

## Libros (EPUB, FB2) e cómics (CBZ)

A app non rexeita ningún libro: se algún capítulo está cifrado, non se pode ler como texto (e a app di por que), pero os datos, a portada e o resto seguen funcionando. MOBI, AZW3 e CBR non van (formatos pechados ou con RAR). O visor de libros amosa só o texto e ten dous modos: «Continuo» (todo seguido, como un PDF: os capítulos van cargándose ao chegar ao final) e «Páxinas» (o capítulo repártese en páxinas; pásase con ← →, a roda do rato, as beiras ou o cadro de páxina). Leva tamaño do texto (regra, + − e 0, ou Ctrl e roda) e tipo de letra (con ou sen serifa); os axustes lémbranse. O de cómics amosa unha páxina cada vez (← →, Inicio e Fin).

| Tipo | Pestana | Que fai |
|---|---|---|
| EPUB | Converter | A TXT, Markdown e PDF (só texto, sen imaxes nin estilos). |
| EPUB | Metadatos | Título, autoría, idioma, editorial, data, palabras clave, descrición, serie e portada, nunha copia nova («-etiquetado»). Só se tocan os campos que cambias; o resto do libro queda tal cal. |
| EPUB | Extraer | A portada, ou as imaxes que se elixan: a lista leva miniaturas e tamaño, con «Todas» e «Ningunha», e só se gardan as marcadas. |
| EPUB | Comprimir | Recomprime as imaxes (JPEG e PNG: calidade e lado máximo) nunha copia «-lixeiro»; só se garda unha imaxe nova se pesa menos. |
| EPUB, FB2 | Información | Título, autoría, idioma, capítulos, palabras, e na vista Avanzada editorial, data, serie, identificador, versión, imaxes e portada. |
| FB2 | Converter | A TXT, Markdown, PDF e EPUB. Extraer: a portada. |
| CBZ | Converter | A PDF (unha páxina por imaxe). |
| CBZ | Extraer | As páxinas que se elixan nas miniaturas, co seu número no nome. |
| CBZ | Comprimir | Recomprime as imaxes nunha copia «-lixeiro». |
| CBZ | Información | Páxinas, tamaño da primeira, peso das imaxes e o que leve `ComicInfo.xml` (serie, número, autoría…). |

Tamén: TXT e Markdown a EPUB (os títulos de nivel 1 e 2, ou liñas como «Capítulo 3», abren capítulo) e PDF a EPUB (só o texto; non se conserva a maquetación).

## Outros

- Subtítulos (SRT, VTT, ASS…): Converter, Resincronizar (desprazar, dous puntos, cambio de cadencia), **Traducir** (galego, español, catalán e inglés con Opus-MT en WebAssembly; baixa uns 120 MB por sentido a primeira vez de Hugging Face e despois traballa sen conexión; o inglés é a ponte; tradución automática, a revisar) e Información.
- Texto e documentos de Office: Converter (Office con Microsoft Office ou LibreOffice) e Información.
- **Office só co texto (sen Office)**: DOCX, ODT, PPTX, ODP, XLSX e ODS léense e conviértense sen Microsoft Office nin LibreOffice. Documentos e presentacións saen a TXT, Markdown e EPUB (títulos polos estilos, énfase, listas, táboas en liñas de «a | b», diapositivas como capítulos co título e as notas do orador como citas); as follas de cálculo, a CSV (a primeira folla con datos, con comiñas dobres), Markdown (unha táboa por folla) e TXT (tabuladores). As datas das follas saen como datas. Non levan a maquetación, as imaxes nin as fórmulas (só o valor). O visor de Office, se non hai Office, amosa o texto igual («Vista só de texto»). Os formatos antigos (DOC, XLS, PPT, RTF) e os documentos con contrasinal non se len; para eles segue valendo Office. Tamén está na web («Documento a texto»).
- **SVG**: Converter a PNG, WebP ou JPG co ancho que se elixa (o alto segue a proporción); o PNG e o WebP poden levar fondo transparente e o JPG leva fondo branco. O fondo escóllese como no resto da app (transparente, branco, negro, gris ou personalizado; o JPG non ten «Transparente»). Tamén está na web.
- Modelos 3D (glTF, FBX, OBJ…): Converter, Escena (visor, apariencia, luz, materiais, texturas) e Información.

## Fóra das pestanas

- **Descargar por ligazón** ⬇: vídeo ou audio dunha ligazón con yt-dlp. Comproba a ligazón co botón Buscar (ou soa, se vén do botón de pegar do trasno) e amosa miniatura, plataforma, título, duración, data (día, mes e ano) e visualizacións; unha lista vai debaixo dos detalles, deixa elixir formato (MP4 ou MKV) e calidade («Orixinal (1080p)» ou unha altura) en vídeo, e formato e calidade en audio. Os erros coñecidos (DRM, vídeo privado, sesión, país, retirado) saen en galego; un vídeo con DRM non se pode descargar, e di como sairá o ficheiro. Se a ligazón é unha lista, amósaa enteira e descarga os vídeos marcados (se un falla, seguen os demais). O sitio onde gardar pregúntase ao premer o botón verde, como no resto da app, e a descarga segue en segundo plano nos procesos. Está no menú do trasno e no buscador (Ctrl+K); o resultado entra na lista. Precisa tamén FFmpeg.
- **Torrents**: pestana aparte («Torrents») do diálogo de descargas, con selector Ligazóns/Torrents arriba. Acepta ligazóns magnet, ligazóns a un `.torrent` ou un ficheiro `.torrent` (botón «Elixir un ficheiro .torrent», ou pegar do portapapeis). Usa un cliente BitTorrent integrado (librqbit, Apache-2.0): non precisa yt-dlp, FFmpeg nin programas externos. «Buscar» lé o nome e os ficheiros (cunha ligazón magnet busca xente que o teña: precisa internet) e deixa marcar cales baixar. Baixa a un cartafol temporal dentro do destino e, ao completarse, móveo co nome do torrent sen pisar nada; ao rematar déixase de compartir, e non se abre ningún porto de entrada. Cancelar borra o que levase. A descarga segue nos procesos.
- **Copiar un disco** 💿 (só na app: un navegador non pode ler unidades): terceira pestana («Discos») da xanela de descargas, con Ligazóns e Torrents; ábrese tamén desde o menú do trasno (círculo exterior) e o buscador (Ctrl+K). A orixe é unha unidade con disco, unha imaxe `.iso` ou `.cue`, ou un cartafol `VIDEO_TS`; soltar calquera deles na ventá abre a xanela en vez de engadilo á lista. Un disco non é un ficheiro, é unha fonte de ficheiros: a xanela amosa o que ten (pistas ou títulos) con caixas para elixir, e o que sae entra na lista como calquera ficheiro.
  - **CD de audio**: lectura directa da unidade, en modo seguro (cada anaco léese ata coincidir dúas veces; avisa dos sectores dubidosos ou perdidos) ou rápido. Sae a FLAC, MP3, M4A, Opus, OGG ou WAV, un por pista ou un só ficheiro cunha folla `.cue`, nun cartafol «Artista - Álbum». «Buscar os nomes en internet» consulta MusicBrainz (só envía o identificador do disco) e trae álbum, artista, ano, títulos e portada; tamén se poden escribir á man. As etiquetas e a portada gárdanse en cada ficheiro. Os pares BIN/CUE léense polo mesmo camiño (serve para probar sen unidade).
  - **DVD de vídeo**: lista os títulos (marca o principal se manda un só; nun disco gravado con varios vídeos, todos os que non son un anaco solto) e pasa cada un a MP4 (o de por defecto: H.264 ou H.265, desentrelazado, píxeles cadrados, un son, subtítulos queimados se se piden e listo para ver en liña, sen volver convertelo) ou a MKV (sen recodificar, con capítulos e os sons e subtítulos elixidos por idioma). Precisa a extensión **FFmpeg completo** (o FFmpeg normal non sabe ler DVD). Cando un título ten pausas (imaxes fixas, negros con espera) ou FFmpeg o corta antes de tempo, a app le as celas do disco ela mesma e comproba a duración do resultado; se aínda así queda curto, avísao. O son LPCM pasa a FLAC sen perdas (Matroska non o admite). Só se considera protexido un disco cos sectores de vídeo cifrados de verdade (un DVD gravado en casa nunca o é). A copia tenta sempre, tamén nun disco cifrado: usa `libdvdcss-2.dll` (64 bits) se a atopa (no cartafol da app, no de FFmpeg, no de VLC ou no PATH); a app non a leva (o aviso do disco ten «Descargar VLC», que abre a páxina oficial: con VLC instalado úsase a súa), e se o disco ía cifrado e non hai biblioteca, copia igual e avisa de que mire o resultado. Usar un disco protexido é responsabilidade de quen o usa, segundo os termos da aplicación.
  - **Disco de datos**: a xanela lista todos os ficheiros que leva a unidade (en orde natural, con tamaño) para elixir cales; «Copiar» lévaos a un cartafol novo coa mesma estrutura (o que non se le á primeira reléese con calma e a unidade máis lenta, e o que queda estragado dise ficheiro a ficheiro; a copia a ISO fai o mesmo cos sectores) e «Engadir á lista» mételos na lista; «Gardar como ISO» copia o volume enteiro (cancelable) e nunca se rende: o que a unidade non deixa ler queda a cero e avísase de cantos sectores foron. En DVD e discos de datos o nome co que se garda (ISO, cartafol, ficheiros) sae do disco, pero pódese cambiar no campo «Nome» (o cartafol, se saen varios títulos) e, en cada título marcado dun DVD, poñerlle o seu propio nome de ficheiro. Os vídeos dun DVD compróbanse antes de entregalos. Un DVD dá un ficheiro por título (un cartafol «Nome» cos títulos se son varios); un ISO de DVD pódese soltar despois na app e pasar a MP4 ou MKV.
- Menú do trasno (círculo interior): Comentario, Descargar por ligazón, Procesos e Axustes; círculo exterior: Descargar torrent, Copiar un disco e Buscar. Engadir ficheiros vai co botón «Engadir» da lista e o buscador. Pegar do portapapeis vai con Ctrl+V (e no buscador): (unha ligazón abre Descargar por ligazón xa comprobándoa; rutas de ficheiros engádense á lista; unha imaxe copiada gárdase como PNG en Imaxes › Arquivos do Trasno e entra na lista), Comentario e Buscar. Mentres o trasno está na xanela, os seus avisos agardan e saen cando volve. O trasno voa da barra á xanela ao abrir Descargar por ligazón, volve ao pechala e vai á barra co billete ao empezar unha descarga.
- **Titorial**: na primeira execución sae unha benvida co trasno en grande; se a persoa quere, seguen nove pasos sobre unha copia da xanela real (lista de ficheiros, visor, columna de ferramentas, botón verde, barra de progreso, menú do trasno e buscador). Antes da xanela de extensións. Repítese desde Axustes → Xeral ou no buscador (Ctrl+K).
- **Actualizacións automáticas**: ao abrir, a app busca unha versión nova en GitHub, descárgaa e instálaa soa cando non hai ningún proceso en marcha (o instalador reinicia a app). Axustes → Xeral e Novidades → Actualizacións teñen o interruptor «Actualizar automaticamente» (acendido por defecto): apagado, non busca nada. Non hai botón manual.
- Buscador de accións (Ctrl+K), atallos de teclado configurables, procesos e historial, Novidades, tema claro e escuro.
- Cartafol vixiado (Axustes → Xeral): mentres a app está aberta, cada ficheiro novo (do tipo do fluxo escollido) que cae no cartafol pasa polo fluxo gardado e o resultado vai a «Procesados», dentro do mesmo cartafol. Agarda a que o ficheiro remate de escribirse (gravacións, capturas), ignora o que xa había ao acendelo e non toca os orixinais. Corre como un proceso máis, na cola.
- Comparar antes e despois: en Comprimir (JPG, PNG, WebP, AVIF) e en Restaurar o visor amosa o resultado en directo; «Ver orixinal» (mantido) e «Comparar» (divisor que se arrastra co rato ou coas frechas, Inicio e Fin) poñen o orixinal á esquerda e o resultado á dereita. Nos modos de tamaño obxectivo non hai vista previa.
- **Fluxo** (pestana en imaxes e vídeos, soltos ou en lote; icona de tres puntos unidos): lista de pasos que se aplican seguidos a cada ficheiro, a modo de receita que se garda co seu nome. Imaxe: redimensionar, comprimir e converter (JPG, PNG, WebP, AVIF). Vídeo: **unir os vídeos** do lote nun só (ao principio; ti elixes: sen recodificar, rápido pero co mesmo formato, ou recodificando, que vale con formatos e tamaños distintos e sae un MP4), comprimir cun perfil de saída (os fixos ou os teus; sempre a MP4) con **límite de tamaño** opcional (GB: se o orixinal xa o pasa, vai directo a ese tamaño; se non, usa o perfil e, se aínda así pasa, repite ao límite), quitar o son, ou quedar só co son (MP3 ou M4A) ao final. Exemplo: unir as dúas partes dun partido, pasalas a MP4 e deixalas por baixo de 2 GB. Cun fluxo que une, marca os vídeos do lote e sae un único ficheiro co nome do primeiro. Cada paso le o resultado do anterior; só queda o ficheiro final, co «-fluxo» no nome, e nunca se pisa nada. O fluxo corre como un só proceso (cola, pausa e reintento).
- Lista de ficheiros: as caixas de marcar agóchanse; un clic abre o ficheiro e o botón «Seleccionar varios ficheiros» (ou Ctrl/Maiús + clic, Espazo ou Ctrl+A) mostra as caixas para traballar con varios á vez. Quitar un ficheiro da lista (ou baleirala) fai que a app deixe de usalo (visor, vistas previas, FFmpeg de fondo) para poder expulsar o USB; se un traballo en marcha ou na cola o usa, pregunta antes e, se se acepta, cancélao. Axustes → Xeral → Ficheiros: «Lembrar a lista ao pechar» (apagado por defecto: a lista empeza baleira).
- Lotes (Converter, Comprimir, Redimensionar, PDF a imaxes, Dividir PDF): cada lote é un proceso visible en Procesos (con progreso e protección ao pechar a app) e deixa elixir o nome dos resultados cun modelo (`{nome}` e `{n}`). Nos procesos (en marcha e no historial) un lote de Converter, Comprimir ou Redimensionar pódese despregar para ver cada ficheiro: se agarda, o avance (cando traballa de un en un), o resultado (tamaño) ou o erro.
- Perfís de vídeo: os perfís fixos usan a GPU se o equipo a ten (NVENC > Quick Sync > AMF > procesador); cambiar o codificador non pasa o perfil a Personalizado; o último perfil elixido lémbrase para o vídeo seguinte e cos perfís fixos os axustes finos quedan recollidos en «Axustes avanzados».
- Procesos: a app leva un traballo á vez; os que se piden mentres hai un en marcha entran nunha **cola** (Procesos → En marcha → Na cola), onde se adianta, atrasa ou quita cada un. O que se cancela ou falla queda en «Para reintentar» ata cerrar a app. Pausar e cancelar valen para o que corre. Axustes → Xeral → Lotes: «Imaxes á vez» (tamén audio e documentos; automático 3) e «Vídeos á vez» (automático 1), de 1 a 4 cada un.
- Menú do clic dereito no Explorador de Windows: converter, comprimir, redimensionar e xirar sen abrir a app. Só o xestiona a copia instalada (as de desenvolvemento nin o mostran): ponse ao día soo con cada versión e cada cambio de idioma, e se apuntaba a outra copia, volve á instalada; Axustes → Xeral permite instalalo ou quitalo.
- Visores propios: imaxe (co botón «Píxeles» para ver cadrados nítidos ao ampliar, útil en pixel art), PDF, audio e vídeo (con pistas), 3D, texto, Office, libros (EPUB, FB2) e cómics (CBZ).

## Extensións opcionais

| Extensión | Para que | Tamaño |
|---|---|---|
| FFmpeg | Todo o audio e vídeo, extraer fotogramas, formatos de imaxe raros. | 115 MB |
| MKVToolNix | Pistas de MKV. | 31 MB |
| whisper.cpp + modelo de voz | Transcribir (Rápida 57 MB, Equilibrada 181 MB, Precisa 514 MB; modelos Whisper cuantizados a 5 bits). | 9 MB + modelo |
| IS-Net (modelo de imaxe) | Quitar fondo. | 170 MB |
| FFmpeg completo | Ler DVD (Copiar un disco). | 72 MB |
| yt-dlp | Descargar por ligazón. | 24 MB |
| Paquetes de idioma de Tesseract | OCR. | 2–15 MB cada un |

Aínda sen facer (ver a folla de ruta): ampliar imaxes con IA (distinto de Redimensionar, que só remostrea), texto a voz e detección de duplicados.

## Versión web (https://arquivosdotrasno.mafeter.com)

Páxinas: **Inicio** (presenta a web, co trasno animado que pestanexa), **Ferramentas** (todas, con buscador e filtro por tipo), **Descarga** (o último instalador de Windows directo desde GitHub Releases, máis ligazóns ao código, ás versións e aos erros) e **Privacidade**. Os ficheiros procésanse no navegador; a páxina de descarga pregunta a GitHub pola última versión só ao abrila.

| Tipo | Ferramentas |
|---|---|
| Imaxe | Converter, Redimensionar, Comprimir, Recortar, Xirar, Restaurar, Quitar o fondo, Recoñecer texto, Dividir, Xuntar, Iconas e Información (EXIF) |
| PDF | Unir, Dividir, Ordenar, Xirar, Recortar márxenes, Marca de auga, Numerar, Comprimir, Imaxes a PDF, PDF a imaxes, PDF a texto, Limpar (metadatos e formularios) e Información |
| Audio e vídeo | Converter audio, Comprimir vídeo, Cortar, Velocidade e volume, Unir audios, Vídeo a GIF, Fotograma e Transcribir |
| Subtítulos | Converter, Resincronizar e Traducir |

Fican só na app: anotar, editar vídeo con vista previa, pistas MKV, descargas por ligazón e torrents, tapar datos nun PDF, editar o texto dun PDF, OCR de PDF, cifrar PDF, visor 3D, Office con Microsoft Office ou LibreOffice, audiolibros con capítulos e o menú do Explorador.
