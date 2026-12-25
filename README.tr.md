[English](README.md)

<p align="center"><img src="assets/brand/github/adaland-banner.png" alt="Adaland"></p>

# Adaland

Adaland, Windows 11 için bir "dynamic island" uygulamasıdır. Ekranın kenarında küçük bir ada durur. Ada medyayı, sesi, panoyu ve hızlı başlatmayı tek yerde toplar.

Ana hedef düşük kaynak kullanımıdır. Release sürümde ölçülen değerler:

- Boşta özel bellek: yaklaşık 5 MB.
- Boşta CPU: 30 saniyede 0 ms.
- Hiçbir bileşen yoklama yapmaz. Sistem verisi olayla gelir.

## Ekran görüntüleri

<p align="center"><img src="assets/brand/github/adaland-features.png" alt="Özellikler"></p>

<p align="center"><img src="assets/brand/github/adaland-demo.gif" alt="Demo" width="720"></p>

## Özellikler

| Özellik | Açıklama |
| --- | --- |
| Ada biçimi | İnce çizgi, yüzen ada veya çentik |
| Konum | Ekranın her kenarı, istenen monitör veya hepsi |
| Medya | Başlık, kapak, oynat/duraklat, ilerleme çubuğu, oynatıcı değiştirme |
| Ses ve parlaklık | Ses ve parlaklık değişince ada gösterir |
| Pil ve kulaklık | Şarj, düşük pil ve kulaklık bağlantı mesajları |
| Zamanlayıcı | Zamanlayıcı, kronometre ve pomodoro |
| Uyanık tutma | Bir düğme ve tepsi menüsü ekranı açık tutar |
| Mikrofon | Bir kısayol onu bütün programlarda sessize alır. Kısayolu seçene kadar kapalıdır |
| USB sÃ¼rÃ¼cÃ¼ler | SÃ¼rÃ¼cÃ¼ hazÄ±r olunca bildirir, tepsi menÃ¼sÃ¼nden Ã§Ä±karÄ±r. VarsayÄ±lan olarak kapalÄ± |
| Ses karÄ±ÅŸtÄ±rÄ±cÄ± | Her program iÃ§in ses dÃ¼zeyi ve sessize alma, ses dÃ¼ÄŸmesinin altÄ±nda |
| Ä°ndirmeler | Biten indirmeler bÄ±rakma rafÄ±na eklenir. VarsayÄ±lan olarak kapalÄ± |
| Hızlı başlatma | 3 yuva |
| Pano geçmişi | Metin, bağlantı ve resim. Varsayılan olarak kapalı |
| Bırakma rafı | Dosya, metin, bağlantı veya resmi adaya bırak. Sonra dışarı sürükle |

## Kullanım

- Adayı açmak için fare ile üzerine gel.
- Sekme değiştirmek için fare tekerini kullan.
- Menü için tepsi simgesine sağ tıkla.
- Alt+H adayı gizler veya gösterir. Ayarlardan değiştirilebilir.

## Ayarlar

Ayarlar sayfasını iki yoldan açabilirsin:

- Tepsi menüsünde "Ayarlar".
- `adaland.exe --settings`

Ayarlar düz bir dosyada durur: `%USERPROFILE%\.config\adaland\config.toml`. Dosyayı elle düzenleyebilirsin. Yanlış bir değer yalnızca kendi anahtarını varsayılana döndürür.

## Betiklerden ileti

Önce ayarlarda "Betiklerinden gelen iletiler" seçeneğini aç. Sonra:

```
adaland.exe --notify "Derleme bitti"
```

- Ada en çok 80 karakterlik tek satırı 5 saniye gösterir. Ada gizliyse sonra gösterir.
- Adaland metni saklamaz. İçindeki hiçbir şeyi açmaz veya çalıştırmaz.
- Windows oturumundaki her program ileti gönderebilir. Diğer programlar komut satırını da görebilir; gizli bilgi gönderme.
- Çıkış kodları: 0 alındı, 1 metin yok, 2 Adaland çalışmıyor, 3 kapalı, 4 yanıt yok.
- PowerShell çıkış kodunu kendiliğinden beklemez: `(Start-Process adaland.exe '--notify "Derleme bitti"' -Wait -PassThru).ExitCode`

## Gizlilik

- Pano ve raf kayıtları diskte şifrelidir. Şifreleme AES-256-GCM kullanır.
- Anahtarı Windows hesabı DPAPI ile korur.
- Parola yöneticilerinin işaretine uyulur.
- Bazı programlar dışarıda bırakılabilir.
- "Ada kapanınca: Unut" seçilirse kayıtlar uygulama kapanınca okunamaz olur.
- Adaland ağa hiç bağlanmaz.
- Çökme olursa ayar klasöründeki `crash.log` yalnız zamanı, sürümü ve kaynak satırını yazar. Kullanıcı verisi yazılmaz. Dosya hiçbir yere gönderilmez.

## Kurulum

Releases sayfasında iki seçenek var:

- **Kurulum:** `Adaland-Setup-<sürüm>.exe`. Yönetici izni istemez, yalnız senin hesabına kurar.
- **Taşınabilir:** `Adaland-<sürüm>-portable.zip`. Klasörü aç ve `adaland.exe`'yi çalıştır. Ayarlar ve kayıtlar aynı klasördeki `data` altında durur.

Kaynaktan derlemek için:

```
cargo build --release
```

Çıktı: `target\release\adaland.exe`.

Diğer komutlar:

```
cargo test
cargo run -p adaland -- --settings
```

### Kaldırma

Kaldırma, ayarları ve şifreli kayıtları bilerek bırakır. Yerleri `%USERPROFILE%\.config\adaland` klasörüdür (ayarlar, `store`, `crash.log`).

Hepsini silmek için:

1. Ayarlardan "Tümünü sil" düğmesini kullan.
2. Klasörü sil.

Taşınabilir sürüm: "Windows ile başla" seçeneğini kapat, sonra program klasörünü sil.

## Teknik bilgi

- Dil: Rust 2024.
- Win32 için `windows` crate kullanılır.
- Çizim: Direct2D ve DirectWrite, WARP aygıtı üzerinde. Pencere kompozisyonu: DirectComposition.
- Donanım GPU aygıtı açılmaz. NVIDIA sürücüsü tek başına yaklaşık 50 MB özel bellek ekler.
- `crates/adaland-core`: platformsuz mantık ve testler.
- `crates/adaland`: Windows uygulaması.
- Toolchain: `stable-x86_64-pc-windows-gnu`.

## Değişiklikler

[CHANGELOG.md](CHANGELOG.md) (İngilizce).

## Durum

- Sürüm: 1.7.0.
- Yalnızca Windows 11.

## Lisans

Adaland [GNU GPL 3.0](LICENSE) ile lisanslıdır. Kodu kullanabilir, değiştirebilir ve dağıtabilirsin. Dağıttığın her sürümün kaynak kodu da aynı lisansla açık olmalıdır.

"Adaland" adı ve logosu lisansa dahil değildir. Değiştirilmiş bir sürümü başka bir adla ve başka bir logoyla dağıt.
