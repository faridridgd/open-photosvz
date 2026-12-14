#!/usr/bin/env python3
"""Generates locales/*.json from one table so key parity is guaranteed.
Usage: python3 tools/gen_locales.py   (run from the repository root)"""
import json, os
# key | en | ms | zh-CN | hi
T = """
app.name|Open PhotosVZ|Open PhotosVZ|Open PhotosVZ|Open PhotosVZ
common.cancel|Cancel|Batal|取消|रद्द करें
common.yes|Yes|Ya|是|हाँ
common.no|No|Tidak|否|नहीं
common.not_available|Not Available|Tidak Tersedia|不可用|उपलब्ध नहीं
toolbar.file|File|Fail|文件|फ़ाइल
toolbar.open_image|Open image…|Buka imej…|打开图片…|छवि खोलें…
toolbar.open_folder|Open folder…|Buka folder…|打开文件夹…|फ़ोल्डर खोलें…
toolbar.recent|Recent|Terkini|最近使用|हाल की
toolbar.save|Save|Simpan|保存|सहेजें
toolbar.export|Export…|Eksport…|导出…|निर्यात…
toolbar.copy_image|Copy image|Salin imej|复制图片|छवि कॉपी करें
toolbar.copy_path|Copy file path|Salin laluan fail|复制文件路径|फ़ाइल पथ कॉपी करें
toolbar.show_in_explorer|Show in File Explorer|Tunjuk dalam File Explorer|在资源管理器中显示|फ़ाइल एक्सप्लोरर में दिखाएँ
toolbar.edit|Edit|Sunting|编辑|संपादित करें
toolbar.properties|Properties|Sifat|属性|गुण
toolbar.gallery|Thumbnails|Imej kecil|缩略图|थंबनेल
toolbar.slideshow|Slideshow|Tayangan slaid|幻灯片放映|स्लाइड शो
toolbar.fullscreen|Fullscreen|Skrin penuh|全屏|पूर्ण स्क्रीन
toolbar.settings|Settings|Tetapan|设置|सेटिंग्स
toolbar.help|Help and About|Bantuan dan Perihal|帮助与关于|सहायता और परिचय
nav.previous|Previous image|Imej sebelumnya|上一张|पिछली छवि
nav.next|Next image|Imej seterusnya|下一张|अगली छवि
nav.zoom_in|Zoom in|Zum masuk|放大|ज़ूम इन
nav.zoom_out|Zoom out|Zum keluar|缩小|ज़ूम आउट
nav.fit|Fit to window|Muat tetingkap|适应窗口|विंडो में फ़िट करें
nav.actual_size|Actual size (100%)|Saiz sebenar (100%)|实际大小 (100%)|वास्तविक आकार (100%)
nav.rotate_cw|Rotate clockwise|Putar ikut jam|顺时针旋转|दक्षिणावर्त घुमाएँ
nav.rotate_ccw|Rotate counter-clockwise|Putar lawan jam|逆时针旋转|वामावर्त घुमाएँ
nav.flip_h|Flip horizontally|Balik mendatar|水平翻转|क्षैतिज पलटें
nav.flip_v|Flip vertically|Balik menegak|垂直翻转|ऊर्ध्वाधर पलटें
nav.start_slideshow|Start slideshow|Mula tayangan slaid|开始幻灯片放映|स्लाइड शो शुरू करें
nav.stop_slideshow|Stop slideshow|Henti tayangan slaid|停止幻灯片放映|स्लाइड शो रोकें
nav.slideshow_interval|Seconds per image|Saat setiap imej|每张图片秒数|प्रति छवि सेकंड
anim.play|Play animation|Main animasi|播放动画|एनिमेशन चलाएँ
anim.pause|Pause animation|Jeda animasi|暂停动画|एनिमेशन रोकें
anim.prev_frame|Previous frame|Bingkai sebelumnya|上一帧|पिछला फ़्रेम
anim.next_frame|Next frame|Bingkai seterusnya|下一帧|अगला फ़्रेम
anim.frame|Frame {frame} / {total}|Bingkai {frame} / {total}|第 {frame} / {total} 帧|फ़्रेम {frame} / {total}
status.image_of|{index} of {total}|{index} daripada {total}|第 {index} 张，共 {total} 张|{total} में से {index}
status.frames|{count} frames|{count} bingkai|{count} 帧|{count} फ़्रेम
status.loading|Loading…|Memuatkan…|正在加载…|लोड हो रहा है…
status.ready|Ready|Sedia|就绪|तैयार
status.portable|Portable mode|Mod mudah alih|便携模式|पोर्टेबल मोड
status.renderer|Renderer:|Perender:|渲染器：|रेंडरर:
status.editing|Editing|Menyunting|编辑中|संपादन जारी
welcome.subtitle|A fast, private and open-source photo viewer and editor|Pelihat dan penyunting foto yang pantas, peribadi dan sumber terbuka|快速、私密、开源的图片查看与编辑器|तेज़, निजी और ओपन-सोर्स फ़ोटो व्यूअर और संपादक
welcome.drop_hint|Drop an image or folder here, or use File → Open|Seret imej atau folder ke sini, atau guna Fail → Buka|将图片或文件夹拖到此处，或使用 文件 → 打开|यहाँ छवि या फ़ोल्डर छोड़ें, या फ़ाइल → खोलें का उपयोग करें
drop.hint|Drop to open|Lepaskan untuk membuka|松开以打开|खोलने के लिए छोड़ें
recent.files|Recent files|Fail terkini|最近的文件|हाल की फ़ाइलें
recent.folders|Recent folders|Folder terkini|最近的文件夹|हाल के फ़ोल्डर
recent.none|No recent items|Tiada item terkini|没有最近项目|कोई हालिया आइटम नहीं
recent.clear|Clear recent list|Kosongkan senarai terkini|清除最近列表|हाल की सूची साफ़ करें
dialog.open_image|Open image|Buka imej|打开图片|छवि खोलें
dialog.open_folder|Open folder|Buka folder|打开文件夹|फ़ोल्डर खोलें
dialog.images|Images|Imej|图片|छवियाँ
error.io|File error|Ralat fail|文件错误|फ़ाइल त्रुटि
error.decode|The image could not be decoded|Imej tidak dapat dinyahkod|无法解码该图片|छवि डिकोड नहीं हो सकी
error.not_found|File not found|Fail tidak ditemui|找不到文件|फ़ाइल नहीं मिली
error.file_too_large|The file is too large to open safely|Fail terlalu besar untuk dibuka dengan selamat|文件过大，无法安全打开|फ़ाइल सुरक्षित रूप से खोलने के लिए बहुत बड़ी है
error.too_large|The image dimensions exceed the safety limits|Dimensi imej melebihi had keselamatan|图片尺寸超过安全限制|छवि के आयाम सुरक्षा सीमा से अधिक हैं
error.unsupported|Unsupported file format|Format fail tidak disokong|不支持的文件格式|असमर्थित फ़ाइल प्रारूप
error.decoder_panic|The image decoder failed on this file (the file may be corrupt)|Penyahkod imej gagal pada fail ini (fail mungkin rosak)|解码器处理此文件失败（文件可能已损坏）|इस फ़ाइल पर डिकोडर विफल रहा (फ़ाइल दूषित हो सकती है)
error.invalid|Invalid operation or value|Operasi atau nilai tidak sah|无效的操作或值|अमान्य संचालन या मान
error.config|Settings error|Ralat tetapan|设置错误|सेटिंग्स त्रुटि
error.platform|System error|Ralat sistem|系统错误|सिस्टम त्रुटि
error.metadata|Metadata error|Ralat metadata|元数据错误|मेटाडेटा त्रुटि
error.empty_folder|This folder contains no supported images|Folder ini tiada imej yang disokong|此文件夹中没有受支持的图片|इस फ़ोल्डर में कोई समर्थित छवि नहीं है
error.planned_format|This format is planned but not supported yet|Format ini dirancang tetapi belum disokong|该格式已列入计划，但尚未支持|यह प्रारूप योजना में है पर अभी समर्थित नहीं है
toast.saved|Saved {name} ({size})|{name} disimpan ({size})|已保存 {name}（{size}）|{name} सहेजी गई ({size})
toast.image_copied|Image copied to clipboard|Imej disalin ke papan keratan|图片已复制到剪贴板|छवि क्लिपबोर्ड पर कॉपी हो गई
toast.path_copied|File path copied|Laluan fail disalin|文件路径已复制|फ़ाइल पथ कॉपी हो गया
toast.props_copied|Properties copied|Sifat disalin|属性已复制|गुण कॉपी हो गए
toast.metadata_exported|Properties exported|Sifat dieksport|属性已导出|गुण निर्यात हो गए
toast.no_changes|There are no changes to save|Tiada perubahan untuk disimpan|没有需要保存的更改|सहेजने के लिए कोई परिवर्तन नहीं
toast.nothing_to_save|Nothing to save|Tiada apa untuk disimpan|没有可保存的内容|सहेजने के लिए कुछ नहीं
toast.open_image_first|Open an image first|Buka imej dahulu|请先打开一张图片|पहले एक छवि खोलें
toast.slideshow_needs_images|The slideshow needs at least two images|Tayangan slaid memerlukan sekurang-kurangnya dua imej|幻灯片放映至少需要两张图片|स्लाइड शो के लिए कम से कम दो छवियाँ चाहिए
toast.cache_cleared|Caches cleared|Cache dikosongkan|缓存已清除|कैश साफ़ किए गए
toast.settings_reset|Settings reset to defaults|Tetapan ditetapkan semula kepada lalai|设置已恢复默认|सेटिंग्स डिफ़ॉल्ट पर रीसेट हुईं
toast.registered|Registered for "Open with" (current user)|Didaftarkan untuk "Buka dengan" (pengguna semasa)|已为“打开方式”注册（当前用户）|"इसके साथ खोलें" के लिए पंजीकृत (वर्तमान उपयोगकर्ता)
toast.unregistered|"Open with" registration removed|Pendaftaran "Buka dengan" dibuang|已移除“打开方式”注册|"इसके साथ खोलें" पंजीकरण हटाया गया
editor.title|Editor|Penyunting|编辑器|संपादक
editor.close|Close editor|Tutup penyunting|关闭编辑器|संपादक बंद करें
editor.animated_warning|Animated image: only the first frame is edited and exported.|Imej beranimasi: hanya bingkai pertama disunting dan dieksport.|动画图片：仅编辑并导出第一帧。|एनिमेटेड छवि: केवल पहला फ़्रेम संपादित और निर्यात होगा।
editor.undo|Undo|Buat asal|撤销|पूर्ववत करें
editor.redo|Redo|Buat semula|重做|फिर से करें
editor.reset_all|Reset all edits|Tetap semula semua suntingan|重置所有编辑|सभी संपादन रीसेट करें
editor.compare|Compare with original|Banding dengan asal|与原图对比|मूल से तुलना करें
editor.original_badge|Original|Asal|原图|मूल
editor.transform|Rotate and flip|Putar dan balik|旋转与翻转|घुमाएँ और पलटें
editor.rotate_cw|Rotate clockwise|Putar ikut jam|顺时针旋转|दक्षिणावर्त घुमाएँ
editor.rotate_ccw|Rotate counter-clockwise|Putar lawan jam|逆时针旋转|वामावर्त घुमाएँ
editor.rotate_180|Rotate 180°|Putar 180°|旋转 180°|180° घुमाएँ
editor.flip_h|Flip horizontally|Balik mendatar|水平翻转|क्षैतिज पलटें
editor.flip_v|Flip vertically|Balik menegak|垂直翻转|ऊर्ध्वाधर पलटें
editor.crop|Crop|Pangkas|裁剪|क्रॉप
editor.crop_start|Select area|Pilih kawasan|选择区域|क्षेत्र चुनें
editor.crop_apply|Apply crop|Guna pangkasan|应用裁剪|क्रॉप लागू करें
editor.crop_cancel|Cancel|Batal|取消|रद्द करें
editor.crop_reset|Reset crop|Tetap semula pangkasan|重置裁剪|क्रॉप रीसेट करें
editor.crop_size|{w} × {h} px|{w} × {h} px|{w} × {h} 像素|{w} × {h} px
aspect.free|Free|Bebas|自由|मुक्त
aspect.original|Original ratio|Nisbah asal|原始比例|मूल अनुपात
aspect.custom|Custom ratio|Nisbah tersuai|自定义比例|कस्टम अनुपात
editor.resize|Resize|Ubah saiz|调整大小|आकार बदलें
editor.resize_pixels|Pixels|Piksel|像素|पिक्सेल
editor.resize_percent|Percent|Peratus|百分比|प्रतिशत
editor.width|Width|Lebar|宽|चौड़ाई
editor.height|Height|Tinggi|高|ऊँचाई
editor.lock_aspect|Keep aspect ratio|Kekalkan nisbah aspek|保持宽高比|अनुपात बनाए रखें
editor.output_size|Output size: {w} × {h} px|Saiz output: {w} × {h} px|输出尺寸：{w} × {h} 像素|आउटपुट आकार: {w} × {h} px
editor.resize_too_large|This size exceeds the safety limits|Saiz ini melebihi had keselamatan|该尺寸超过安全限制|यह आकार सुरक्षा सीमा से अधिक है
editor.resize_reset|Reset size|Tetap semula saiz|重置尺寸|आकार रीसेट करें
editor.filter.nearest|Nearest neighbour|Jiran terdekat|最近邻|निकटतम पड़ोसी
editor.filter.bilinear|Bilinear|Bilinear|双线性|बाइलिनियर
editor.filter.bicubic|Bicubic|Bikubik|双三次|बाइक्यूबिक
editor.filter.lanczos3|Lanczos3|Lanczos3|Lanczos3|Lanczos3
editor.adjustments|Adjustments|Pelarasan|调整|समायोजन
editor.reset_slider|Reset (or double-click the slider)|Tetap semula (atau klik dua kali peluncur)|重置（或双击滑块）|रीसेट करें (या स्लाइडर पर डबल-क्लिक करें)
editor.reset_adjustments|Reset adjustments|Tetap semula pelarasan|重置调整|समायोजन रीसेट करें
adj.brightness|Brightness|Kecerahan|亮度|चमक
adj.contrast|Contrast|Kontras|对比度|कंट्रास्ट
adj.saturation|Saturation|Ketepuan|饱和度|संतृप्ति
adj.exposure|Exposure|Pendedahan|曝光|एक्सपोज़र
adj.gamma|Gamma|Gama|伽马|गामा
adj.hue|Hue|Rona|色相|ह्यू
adj.sharpness|Sharpness|Ketajaman|锐度|तीक्ष्णता
adj.temperature|Temperature|Suhu warna|色温|तापमान
adj.grayscale|Grayscale|Skala kelabu|灰度|ग्रेस्केल
adj.sepia|Sepia|Sepia|复古棕|सेपिया
adj.invert|Invert colours|Songsangkan warna|反色|रंग उलटें
editor.save_section|Save|Simpan|保存|सहेजें
editor.original_safe|Your original file is never changed unless you choose to overwrite it.|Fail asal anda tidak akan diubah melainkan anda memilih untuk menimpanya.|除非您选择覆盖，否则原始文件不会被修改。|जब तक आप ओवरराइट न चुनें, आपकी मूल फ़ाइल नहीं बदलती।
editor.save_overwrite|Overwrite original…|Timpa fail asal…|覆盖原文件…|मूल को ओवरराइट करें…
editor.save_as|Save as…|Simpan sebagai…|另存为…|इस रूप में सहेजें…
editor.exporting|Saving…|Menyimpan…|正在保存…|सहेजा जा रहा है…
confirm.overwrite_title|Overwrite the original file?|Timpa fail asal?|覆盖原始文件？|मूल फ़ाइल ओवरराइट करें?
confirm.overwrite_body|This replaces the original on disk and cannot be undone.|Ini menggantikan fail asal pada cakera dan tidak boleh dibuat asal.|这将替换磁盘上的原始文件，且无法撤销。|यह डिस्क पर मूल फ़ाइल को बदल देगा और पूर्ववत नहीं किया जा सकता।
confirm.overwrite_yes|Overwrite|Timpa|覆盖|ओवरराइट करें
confirm.discard_title|Discard unsaved edits?|Buang suntingan yang belum disimpan?|放弃未保存的编辑？|बिना सहेजे संपादन छोड़ें?
confirm.discard_body|Your edits have not been saved and will be lost.|Suntingan anda belum disimpan dan akan hilang.|您的编辑尚未保存，将会丢失。|आपके संपादन सहेजे नहीं गए हैं और खो जाएँगे।
confirm.discard_yes|Discard|Buang|放弃|छोड़ दें
export.title|Export image|Eksport imej|导出图片|छवि निर्यात करें
export.title_new|Export as new file|Eksport sebagai fail baharu|导出为新文件|नई फ़ाइल के रूप में निर्यात करें
export.format|Format|Format|格式|प्रारूप
export.quality|Quality|Kualiti|质量|गुणवत्ता
export.png_compression|PNG compression|Mampatan PNG|PNG 压缩|PNG संपीड़न
export.png_fast|Fast|Pantas|快速|तेज़
export.png_default|Balanced|Seimbang|均衡|संतुलित
export.png_best|Smallest|Terkecil|最小体积|सबसे छोटा
export.webp_lossless|Lossless (WebP lossy export is not available)|Tanpa kehilangan (eksport WebP lossy tidak tersedia)|无损（不支持 WebP 有损导出）|लॉसलेस (WebP लॉसी निर्यात उपलब्ध नहीं)
export.metadata|Metadata|Metadata|元数据|मेटाडेटा
export.strip_metadata|Remove metadata (EXIF, GPS)|Buang metadata (EXIF, GPS)|移除元数据（EXIF、GPS）|मेटाडेटा हटाएँ (EXIF, GPS)
export.dimensions|Dimensions|Dimensi|尺寸|आयाम
export.estimated_size|Estimated size|Anggaran saiz|预计大小|अनुमानित आकार
export.estimate|Estimate|Anggar|估算|अनुमान लगाएँ
export.export|Export…|Eksport…|导出…|निर्यात…
export.export_new|Export new file|Eksport fail baharu|导出新文件|नई फ़ाइल निर्यात करें
export.save_dialog|Save image as|Simpan imej sebagai|图片另存为|छवि को इस रूप में सहेजें
export.warn_animated|Animated images are exported as a single still frame.|Imej beranimasi dieksport sebagai satu bingkai pegun.|动画图片将导出为单帧静态图。|एनिमेटेड छवियाँ एक स्थिर फ़्रेम के रूप में निर्यात होती हैं।
export.warn_transparency|This format has no transparency; transparent areas become white.|Format ini tiada ketelusan; kawasan lutsinar menjadi putih.|该格式不支持透明，透明区域将变为白色。|इस प्रारूप में पारदर्शिता नहीं है; पारदर्शी क्षेत्र सफ़ेद हो जाएँगे।
export.warn_metadata|Metadata can only be preserved for JPEG and PNG output.|Metadata hanya boleh dikekalkan untuk output JPEG dan PNG.|仅 JPEG 和 PNG 输出可保留元数据。|मेटाडेटा केवल JPEG और PNG आउटपुट में सुरक्षित रखा जा सकता है।
export.warn_no_metadata|The source image has no EXIF metadata to preserve.|Imej sumber tiada metadata EXIF untuk dikekalkan.|源图片没有可保留的 EXIF 元数据。|स्रोत छवि में सुरक्षित रखने योग्य EXIF मेटाडेटा नहीं है।
props.title|Properties|Sifat|属性|गुण
props.no_image|No image is open|Tiada imej dibuka|没有打开的图片|कोई छवि खुली नहीं है
props.copy_all|Copy all|Salin semua|全部复制|सभी कॉपी करें
props.copy_value|Copy value|Salin nilai|复制值|मान कॉपी करें
props.export_json|Export JSON|Eksport JSON|导出 JSON|JSON निर्यात करें
props.export_txt|Export TXT|Eksport TXT|导出 TXT|TXT निर्यात करें
props.export_title|Export properties|Eksport sifat|导出属性|गुण निर्यात करें
props.calculate|Calculate|Kira|计算|गणना करें
props.copy_coordinates|Copy coordinates|Salin koordinat|复制坐标|निर्देशांक कॉपी करें
props.gps_privacy|Coordinates are shown as text only. No map is loaded and nothing is sent online.|Koordinat dipaparkan sebagai teks sahaja. Tiada peta dimuatkan dan tiada apa dihantar ke dalam talian.|坐标仅以文本显示，不加载地图，也不会发送到网络。|निर्देशांक केवल पाठ के रूप में दिखाए जाते हैं। कोई मानचित्र लोड नहीं होता और कुछ ऑनलाइन नहीं भेजा जाता।
section.general|File|Fail|文件|फ़ाइल
section.image|Image|Imej|图片|छवि
section.exif|Camera (EXIF)|Kamera (EXIF)|相机 (EXIF)|कैमरा (EXIF)
section.gps|Location (GPS)|Lokasi (GPS)|位置 (GPS)|स्थान (GPS)
prop.file_name|File name|Nama fail|文件名|फ़ाइल नाम
prop.file_extension|Extension|Sambungan|扩展名|एक्सटेंशन
prop.file_type|File type|Jenis fail|文件类型|फ़ाइल प्रकार
prop.file_path|Path|Laluan|路径|पथ
prop.file_size|File size|Saiz fail|文件大小|फ़ाइल आकार
prop.date_created|Created|Dicipta|创建时间|बनाई गई
prop.date_modified|Modified|Diubah suai|修改时间|संशोधित
prop.date_accessed|Accessed|Diakses|访问时间|एक्सेस की गई
prop.read_only|Read-only|Baca sahaja|只读|केवल पढ़ने योग्य
prop.sha256|SHA-256|SHA-256|SHA-256|SHA-256
prop.width|Width|Lebar|宽度|चौड़ाई
prop.height|Height|Tinggi|高度|ऊँचाई
prop.megapixels|Megapixels|Megapiksel|百万像素|मेगापिक्सेल
prop.aspect_ratio|Aspect ratio|Nisbah aspek|宽高比|आस्पेक्ट अनुपात
prop.orientation|Orientation|Orientasi|方向|अभिविन्यास
prop.format|Format|Format|格式|प्रारूप
prop.color_type|Colour type|Jenis warna|颜色类型|रंग प्रकार
prop.bit_depth|Bit depth|Kedalaman bit|位深度|बिट गहराई
prop.alpha|Transparency (alpha)|Ketelusan (alfa)|透明度 (Alpha)|पारदर्शिता (अल्फ़ा)
prop.color_space|Colour space|Ruang warna|色彩空间|रंग स्थान
prop.icc_profile|ICC profile|Profil ICC|ICC 配置文件|ICC प्रोफ़ाइल
prop.dpi_x|Horizontal DPI|DPI mendatar|水平 DPI|क्षैतिज DPI
prop.dpi_y|Vertical DPI|DPI menegak|垂直 DPI|ऊर्ध्वाधर DPI
prop.compression|Compression|Mampatan|压缩|संपीड़न
prop.frame_count|Frames|Bingkai|帧数|फ़्रेम
prop.duration|Duration|Tempoh|时长|अवधि
prop.camera_make|Camera make|Pengeluar kamera|相机品牌|कैमरा निर्माता
prop.camera_model|Camera model|Model kamera|相机型号|कैमरा मॉडल
prop.lens_make|Lens make|Pengeluar kanta|镜头品牌|लेंस निर्माता
prop.lens_model|Lens model|Model kanta|镜头型号|लेंस मॉडल
prop.date_taken|Date taken|Tarikh diambil|拍摄日期|खींची गई तिथि
prop.exposure_time|Exposure time|Masa pendedahan|曝光时间|एक्सपोज़र समय
prop.shutter_speed|Shutter speed|Kelajuan pengatup|快门速度|शटर गति
prop.aperture|Aperture|Apertur|光圈|अपर्चर
prop.iso|ISO|ISO|ISO|ISO
prop.focal_length|Focal length|Jarak fokus|焦距|फ़ोकल लंबाई
prop.flash|Flash|Denyar|闪光灯|फ़्लैश
prop.exposure_bias|Exposure compensation|Pampasan pendedahan|曝光补偿|एक्सपोज़र क्षतिपूर्ति
prop.white_balance|White balance|Imbangan putih|白平衡|व्हाइट बैलेंस
prop.metering_mode|Metering mode|Mod ukuran cahaya|测光模式|मीटरिंग मोड
prop.exposure_program|Exposure program|Program pendedahan|曝光程序|एक्सपोज़र प्रोग्राम
prop.exif_orientation|EXIF orientation|Orientasi EXIF|EXIF 方向|EXIF अभिविन्यास
prop.software|Software|Perisian|软件|सॉफ़्टवेयर
prop.copyright|Copyright|Hak cipta|版权|कॉपीराइट
prop.artist|Artist|Artis|作者|कलाकार
prop.gps_latitude|Latitude|Latitud|纬度|अक्षांश
prop.gps_longitude|Longitude|Longitud|经度|देशांतर
prop.gps_altitude|Altitude|Altitud|海拔|ऊँचाई (समुद्र तल से)
prop.gps_timestamp|GPS time|Masa GPS|GPS 时间|GPS समय
settings.title|Settings|Tetapan|设置|सेटिंग्स
settings.appearance|Appearance|Penampilan|外观|दिखावट
settings.theme|Theme|Tema|主题|थीम
settings.theme_system|System|Sistem|跟随系统|सिस्टम
settings.theme_light|Light|Cerah|浅色|हल्का
settings.theme_dark|Dark|Gelap|深色|गहरा
settings.accent|Accent colour|Warna aksen|强调色|एक्सेंट रंग
settings.accent_reset|Reset|Tetap semula|重置|रीसेट
settings.language|Language|Bahasa|语言|भाषा
settings.ui_scale|Interface scale|Skala antara muka|界面缩放|इंटरफ़ेस स्केल
settings.viewing|Viewing|Paparan|查看|देखना
settings.default_zoom|Default zoom|Zum lalai|默认缩放|डिफ़ॉल्ट ज़ूम
settings.zoom_fit|Fit to window|Muat tetingkap|适应窗口|विंडो में फ़िट
settings.zoom_actual|Actual size|Saiz sebenar|实际大小|वास्तविक आकार
settings.slideshow|Slideshow interval|Sela tayangan slaid|幻灯片间隔|स्लाइड शो अंतराल
settings.thumbnail_size|Thumbnail size|Saiz imej kecil|缩略图大小|थंबनेल आकार
settings.thumbnail_cache|Thumbnail cache limit|Had cache imej kecil|缩略图缓存上限|थंबनेल कैश सीमा
settings.export|Export defaults|Lalai eksport|导出默认值|निर्यात डिफ़ॉल्ट
settings.default_format|Default format|Format lalai|默认格式|डिफ़ॉल्ट प्रारूप
settings.default_quality|Default JPEG quality|Kualiti JPEG lalai|默认 JPEG 质量|डिफ़ॉल्ट JPEG गुणवत्ता
settings.rendering|Rendering backend|Bahagian belakang pemaparan|渲染后端|रेंडरिंग बैकएंड
settings.backend_glow|OpenGL (glow)|OpenGL (glow)|OpenGL (glow)|OpenGL (glow)
settings.backend_wgpu|WGPU (DirectX 12 / Vulkan)|WGPU (DirectX 12 / Vulkan)|WGPU (DirectX 12 / Vulkan)|WGPU (DirectX 12 / Vulkan)
settings.backend_note|Active now: {active}. A change takes effect after restarting the app.|Aktif sekarang: {active}. Perubahan berkuat kuasa selepas aplikasi dimulakan semula.|当前使用：{active}。更改在重启应用后生效。|अभी सक्रिय: {active}। परिवर्तन ऐप पुनः आरंभ करने के बाद लागू होगा।
settings.backend_single|This build contains only one rendering backend.|Binaan ini hanya mengandungi satu bahagian belakang pemaparan.|此构建仅包含一种渲染后端。|इस बिल्ड में केवल एक रेंडरिंग बैकएंड है।
settings.windows|Windows integration|Integrasi Windows|Windows 集成|Windows एकीकरण
settings.windows_note|Adds Open PhotosVZ to the "Open with" list for supported image types (current user only). Your default app is never changed automatically.|Menambah Open PhotosVZ ke senarai "Buka dengan" untuk jenis imej yang disokong (pengguna semasa sahaja). Aplikasi lalai anda tidak ditukar secara automatik.|将 Open PhotosVZ 添加到受支持图片类型的“打开方式”列表（仅当前用户）。不会自动更改您的默认应用。|समर्थित छवि प्रकारों के लिए Open PhotosVZ को "इसके साथ खोलें" सूची में जोड़ता है (केवल वर्तमान उपयोगकर्ता)। आपका डिफ़ॉल्ट ऐप कभी अपने-आप नहीं बदलता।
settings.windows_only|Available on Windows only.|Hanya tersedia di Windows.|仅在 Windows 上可用。|केवल Windows पर उपलब्ध।
settings.register_open_with|Add to "Open with"|Tambah ke "Buka dengan"|添加到“打开方式”|"इसके साथ खोलें" में जोड़ें
settings.unregister_open_with|Remove from "Open with"|Buang daripada "Buka dengan"|从“打开方式”移除|"इसके साथ खोलें" से हटाएँ
settings.default_apps|Open Windows default apps…|Buka aplikasi lalai Windows…|打开 Windows 默认应用…|Windows डिफ़ॉल्ट ऐप खोलें…
settings.data|Data and privacy|Data dan privasi|数据与隐私|डेटा और गोपनीयता
settings.data_dir|Settings folder|Folder tetapan|设置文件夹|सेटिंग्स फ़ोल्डर
settings.portable_on|Portable mode is active: settings are stored next to the program.|Mod mudah alih aktif: tetapan disimpan bersebelahan program.|便携模式已启用：设置保存在程序旁边。|पोर्टेबल मोड सक्रिय है: सेटिंग्स प्रोग्राम के पास सहेजी जाती हैं।
settings.clear_cache|Clear caches|Kosongkan cache|清除缓存|कैश साफ़ करें
settings.clear_recent|Clear recent lists|Kosongkan senarai terkini|清除最近列表|हाल की सूचियाँ साफ़ करें
settings.reset|Reset all settings…|Tetap semula semua tetapan…|重置所有设置…|सभी सेटिंग्स रीसेट करें…
settings.reset_confirm|Click again to confirm reset|Klik sekali lagi untuk sahkan|再次点击以确认重置|रीसेट की पुष्टि के लिए फिर क्लिक करें
settings.shortcuts|Keyboard shortcuts|Pintasan papan kekunci|键盘快捷键|कीबोर्ड शॉर्टकट
settings.shortcuts_note|To customise, edit the "shortcuts" section of settings.json.|Untuk menyesuaikan, sunting bahagian "shortcuts" dalam settings.json.|如需自定义，请编辑 settings.json 中的 "shortcuts" 部分。|अनुकूलित करने के लिए settings.json का "shortcuts" भाग संपादित करें।
cmd.open|Open image|Buka imej|打开图片|छवि खोलें
cmd.open_folder|Open folder|Buka folder|打开文件夹|फ़ोल्डर खोलें
cmd.save|Save|Simpan|保存|सहेजें
cmd.save_as|Save as|Simpan sebagai|另存为|इस रूप में सहेजें
cmd.undo|Undo|Buat asal|撤销|पूर्ववत करें
cmd.redo|Redo|Buat semula|重做|फिर से करें
cmd.copy_image|Copy image|Salin imej|复制图片|छवि कॉपी करें
cmd.previous|Previous image|Imej sebelumnya|上一张|पिछली छवि
cmd.next|Next image|Imej seterusnya|下一张|अगली छवि
cmd.zoom_in|Zoom in|Zum masuk|放大|ज़ूम इन
cmd.zoom_out|Zoom out|Zum keluar|缩小|ज़ूम आउट
cmd.fit_to_window|Fit to window|Muat tetingkap|适应窗口|विंडो में फ़िट करें
cmd.actual_size|Actual size|Saiz sebenar|实际大小|वास्तविक आकार
cmd.rotate_cw|Rotate clockwise|Putar ikut jam|顺时针旋转|दक्षिणावर्त घुमाएँ
cmd.toggle_editor|Toggle editor|Togol penyunting|切换编辑器|संपादक टॉगल करें
cmd.toggle_properties|Toggle properties|Togol sifat|切换属性面板|गुण पैनल टॉगल करें
cmd.fullscreen|Fullscreen|Skrin penuh|全屏|पूर्ण स्क्रीन
cmd.slideshow|Slideshow|Tayangan slaid|幻灯片放映|स्लाइड शो
cmd.escape|Exit / cancel|Keluar / batal|退出 / 取消|बाहर निकलें / रद्द करें
about.title|About Open PhotosVZ|Perihal Open PhotosVZ|关于 Open PhotosVZ|Open PhotosVZ के बारे में
about.description|A free, open-source photo viewer and basic editor for Windows. It works fully offline.|Pelihat foto dan penyunting asas percuma dan sumber terbuka untuk Windows. Ia berfungsi sepenuhnya di luar talian.|适用于 Windows 的免费开源图片查看器与基础编辑器，完全离线工作。|Windows के लिए एक मुफ़्त, ओपन-सोर्स फ़ोटो व्यूअर और बुनियादी संपादक। यह पूरी तरह ऑफ़लाइन काम करता है।
about.application|Application|Aplikasi|应用程序|एप्लिकेशन
about.version|Version|Versi|版本|संस्करण
about.developer|Developer|Pembangun|开发者|डेवलपर
about.license|Licence|Lesen|许可证|लाइसेंस
about.github|GitHub repository|Repositori GitHub|GitHub 仓库|GitHub रिपॉज़िटरी
about.source_code|Source code|Kod sumber|源代码|स्रोत कोड
about.issue_tracker|Report an issue|Laporkan isu|报告问题|समस्या दर्ज करें
about.license_link|MIT licence|Lesen MIT|MIT 许可证|MIT लाइसेंस
about.third_party|Third-party licences|Lesen pihak ketiga|第三方许可证|तृतीय-पक्ष लाइसेंस
about.privacy_note|No telemetry, no ads, no accounts. Your images never leave your computer.|Tiada telemetri, tiada iklan, tiada akaun. Imej anda tidak pernah meninggalkan komputer anda.|无遥测、无广告、无需账户。您的图片不会离开您的电脑。|कोई टेलीमेट्री, विज्ञापन या खाते नहीं। आपकी छवियाँ आपके कंप्यूटर से बाहर नहीं जातीं।
"""
rows=[l.split("|") for l in T.strip().splitlines()]
os.makedirs("locales",exist_ok=True)
for i,code in enumerate(["en","ms","zh-CN","hi"],start=1):
    d={}
    for r in rows:
        assert len(r)==5,r
        assert r[0] not in d,r[0]
        d[r[0]]=r[i]
    json.dump(d,open(f"locales/{code}.json","w",encoding="utf-8"),ensure_ascii=False,indent=2,sort_keys=True)
    open(f"locales/{code}.json","a").write("\n")
print(len(rows),"keys")
