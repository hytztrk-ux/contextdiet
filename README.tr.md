<p align="center">
  <img src="assets/banner.svg" alt="contextdiet: Claude Code'un her turda yüklediği şeyleri azaltın. Çevrimdışı. Geri alınabilir." width="820">
</p>

<p align="center">
  Claude Code ve Claude uygulaması için iki eklenti. Claude Code'da ContextDiet: Her turda bedelini ödediğiniz skill, eklenti, MCP sunucusu ve bellek dosyalarını bulan, projenin neye ihtiyacı olmadığını gösteren ve bunları yalnızca o proje için, yedek alarak ve geri alınabilir biçimde kapatan bir Claude Code eklentisi. Claude uygulamasında ise yardımcı skill, <code>/context</code> dökümünü okuyup neyi kapatmanız gerektiğini ve ne zaman yeni sohbet açmanız gerektiğini söyler.
</p>

<p align="center">
  <a href="https://github.com/hytztrk-ux/contextdiet/actions/workflows/ci.yml"><img src="https://github.com/hytztrk-ux/contextdiet/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT lisansı"></a>
  <img src="https://img.shields.io/badge/rust-1.88%2B-orange.svg" alt="Rust 1.88+">
  <img src="https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey.svg" alt="Linux, macOS, Windows">
</p>

<p align="center">
  <a href="README.md">English</a> · <b>Türkçe</b>
</p>

---

## Neden

Claude Code bir oturum başlarken yüklediği her şeyi her mesajda yeniden gönderir: her skill'in adı
ve açıklaması, etkin eklentilerin içindeki skill'ler, bellek dosyalarınız (`CLAUDE.md`). Bir Rust
projesinde PHP skill paketi boşuna token harcar; uzun bir konuşma da sonraki her mesajı daha
pahalı yapar. ContextDiet bu sabit yükü ölçer, projenin onsuz yapabileceklerini söyler, bunları
yalnızca bu proje için kapatır ve doğru anda `/compact` yapmanızı hatırlatır.

Burada belirli bir tasarruf vaadi yok: sonuç tamamen sizde nelerin kurulu olduğuna bağlı.
Bkz. [Ölçülen sonuçlar](#ölçülen-sonuçlar).

## Hangisine ihtiyacım var?

Bu depoda iki eklenti var, çünkü Claude Code ile Claude uygulaması (sohbet ve Cowork) aynı şeyleri
çalıştıramıyor.

| Kullandığınız | Kurulacak | Ne yapar |
|---------------|-----------|----------|
| Claude Code (terminal, IDE eklentileri, masaüstü Code sekmesi) | `contextdiet` | Sabit yükü ölçer, öğeleri proje başına geri alınabilir biçimde kapatır, uyarır ve durum satırı sunar. |
| Claude uygulaması (sohbet ve Cowork) | `contextdiet-app` | Yapıştırdığınız `/context` dökümünü açıklar ve neyin kapatılabileceğini önerir. Kapatmayı siz yaparsınız. |

Ana eklenti Claude uygulamasında çalışmaz: çalıştırılabilir dosyalarla gelir ve Anthropic'in
[platform desteği](https://claude.com/docs/plugins/platform-support) sayfasına göre en üst düzeyde
`bin/` klasörü olan bir eklenti sohbette ya da Cowork'te kurulamaz (sohbette hook'lar da yok sayılır).
Uygulama yardımcısının ayrı, yalnızca skill içeren bir eklenti olmasının nedeni budur. Bkz.
[Claude uygulaması yardımcısı](#claude-uygulaması-yardımcısı).

## Hızlı başlangıç

Claude Code içinde iki komut:

```
/plugin marketplace add hytztrk-ux/contextdiet
/plugin install contextdiet@contextdiet
```

Sonra, hafifletmek istediğiniz projede:

```
/contextdiet
```

Eklenti Linux, macOS ve Windows için hazır derlenmiş dosyalarla gelir; indirme ya da derleme adımı
yoktur. ContextDiet'in kendi komutu skill listesinde token harcamaz (modelden gizlidir, yalnızca
siz yazınca çalışır).

## Üç adım

1. **Ölç.** `/contextdiet` (`/contextdiet scan` ile aynı) her turdaki sabit yükü ve kuralların bu
   proje için kapatmayı önerdiklerini listeler. Hiçbir şey değiştirmez.
2. **Kapat.** `/contextdiet apply` planı gösterir, onayınızı ister, ayarlarınızı yedekler ve
   değişikliği yazar. Etkili olması için `/reload-plugins` çalıştırın ya da yeni bir oturum açın.
3. **Farkı gör.** Yeni sabit yükü görmek için `/contextdiet` komutunu yeniden çalıştırın ve Claude
   Code'un gerçekte ne yüklediğini `/context` ile kontrol edin. ContextDiet bunu kendisi göremez,
   bkz. [Neleri yapamaz, neleri göremez](#contextdiet-neleri-yapamaz-neleri-göremez).

Örnek `scan` çıktısı. Derlenmiş programın küçük, geçici bir deneme klasörü üzerinde (bir Rust
projesinde dört eklenti, bir skill, iki MCP sunucusu ve bir `CLAUDE.md`) gerçekten çalıştırılmasıyla
üretildi; bu yüzden rakamlar küçük ve gerçek bir kurulum hakkında hiçbir şey söylemiyor:

```text
ContextDiet taraması
Her turda yüklenen sabit yük: ≈1014 jeton

Türe göre dağılım
  Eklentiler: 4 (≈198 jeton)
  Beceriler: 1 (≈22 jeton)
  MCP sunucuları: 2 (≈0 jeton)
  Bellek dosyaları: 1 (≈794 jeton)

En büyük 5 öğe
  1. CLAUDE.md (bellek dosyası) ≈794 jeton
  2. laravel-kit (eklenti) ≈81 jeton
  3. wordpress-tools (eklenti) ≈61 jeton
  4. rust-helper (eklenti) ≈32 jeton
  5. swift-ui (eklenti) ≈24 jeton

Kapatılması önerilenler
  - laravel-kit (eklenti): php ile ilgili, bu proje ise php kullanmıyor [≈81 jeton]
  - wordpress-tools (eklenti): php ile ilgili, bu proje ise php kullanmıyor [≈61 jeton]
  - swift-ui (eklenti): swift ile ilgili, bu proje ise swift kullanmıyor [≈24 jeton]
  Emin olunamayanlar: 3

Not: MCP araç tanımları ölçülmez: Claude Code bunları genellikle araç araması üzerinden ihtiyaç anında yükler ve boyutları sunucu çalıştırılmadan bilinemez.
Toplam tasarruf: ≈166 jeton. Önerileri uygulamak için `/contextdiet apply` komutunu çalıştırın.
```

Tahmin olan her rakamın başında `≈` bulunur. Ayarlarla kapatılamayan öğeler ayrı listelenir ve
tasarruf toplamına katılmaz.

## Komutlar

| Komut | |
|-------|---|
| `/contextdiet` ya da `/contextdiet scan` | Sabit yükü ölçer ve önerileri gösterir. Yalnızca okur. |
| `/contextdiet apply` | Planı gösterir (deneme çalıştırması), sorar, ancak açık bir evetten sonra yazar. |
| `/contextdiet undo` | Son `apply` öncesindeki ayarları geri yükler. |
| `/contextdiet profile [--redo] [--share]` | Kuralların karar veremediği öğelere, proje başına bir kez, yardımcı bir ajanla karar verir. `--redo` yeniden karar verir, `--share` yerel dosya yerine ekip için `.claude/contextdiet.json` yazar. |
| `/contextdiet settings [ANAHTAR [DEĞER]]` | Aşağıdaki ayarları gösterir ya da değiştirir. |
| `/contextdiet status` | Durum satırını açıklar, elle ekleyeceğiniz satırı gösterir. Hiçbir şeyi değiştirmez. |

Aynı program terminalden de kullanılabilir, başlatıcı üzerinden ya da doğrudan:

```sh
contextdiet scan [--project DIR] [--json]
contextdiet apply [--project DIR] [--dry-run] [--yes] [--only ID,ID]
contextdiet undo [--project DIR]
contextdiet config get [ANAHTAR]
contextdiet config set ANAHTAR DEĞER
contextdiet profile candidates [--project DIR]
contextdiet profile save --model AD [--share] [--project DIR]    # kararlar JSON olarak stdin'den
contextdiet statusline                                           # durum satırı JSON'u stdin'den
```

`--yes` olmadan `apply` planı yazdırır ve 3 koduyla çıkar; `--dry-run` 0 koduyla çıkar.

### Profil

Kuralların karar veremediği öğeler için `/contextdiet profile` bir yardımcı ajana (modeli
`profile_model` ayarından gelir, varsayılan `sonnet`) bir kez sorar, size sakla/kapat tablosunu
gösterir ve onayladığınız kararları `.claude/contextdiet.local.json` dosyasına kaydeder. Profil
yalnızca kararsız öğeleri belirler; bir kuralı asla ezmez, kapatılamayan öğelere de dokunmaz. Sonrasında
kararları hangi modelin verdiğinden bağımsız olarak sonuç her çalıştırmada aynıdır.

## Uyarılar

Uyarılar bilerek seyrek tutulur. Modelin değil hook'ların yazdığı satırlardır; hook'lar bunları
Claude Code'un kullanıcıya dönük `systemMessage` alanıyla iletir, bu alan modele değil size
yöneliktir. Aşağıdaki durum satırı ise modelin bağlamına girmeyeceği garanti olan tek kanaldır.

- **Oturum açılışı.** Bu proje turda en az `warn_min_savings` token tasarruf edebiliyorsa bunu
  söyleyen tek bir satır çıkar; proje başına günde en fazla bir kez (öneriler değişirse yeniden).
  Son seferden beri kaç yeni öğe geldiğini de belirtir.
- **Compact.** Bir yanıttan sonra bağlam yüzde `compact_threshold` seviyesine (varsayılan 60)
  ulaşınca, şimdi `/compact` yapmanın sonraki her mesajı ucuzlatacağını söyleyen tek satır çıkar;
  oturum başına bir kez. Yine oturum başına bir kez, bir görev bitmiş göründüğünde (tüm yapılacaklar
  tamamlandı, commit ya da PR açıldı, bir test çalıştırması geçti) ve bağlam en az yüzde
  `task_done_min` doluyken, `/compact` için iyi bir an olduğunu önerir.

İkisi de hook'un `systemMessage` alanıyla iletilir. Claude Code'un bu alanı nerede ve gösterip
göstermediği Claude Code sürümüne bağlıdır; bu iki olay için gerçek bir oturumda henüz doğrulamadık.
Aşağıdaki isteğe bağlı durum satırı buna bağlı değildir.

### İsteğe bağlı durum satırı

`contextdiet statusline`, Claude Code'un verdiği durum satırı JSON'undan tek kısa bir satır yazar:

```
ctx 43% · fixed ≈12.4k
```

`ctx` bağlam doluluğu (toplam girdi token'ı bölü bağlam penceresi boyutu), `fixed` ise mevcut
projenin her turdaki sabit yüküdür. Doluluk `compact_threshold` seviyesine ulaşınca sona ` · /compact`
eklenir. Konuşma kaydını okumaz ve model bunu hiç görmez; bu yüzden compact hatırlatması için
garantili sıfır-token kanalı budur.

Claude Code eklentileri durum satırı getiremez, bu yüzden bu sizin ekleyeceğiniz bir ayardır.
`/contextdiet status` satırı gösterir; şekli şöyle (önce `~/.claude/settings.json` dosyasını yedekleyin,
Windows'ta düz eğik çizgi kullanın):

```json
"statusLine": { "type": "command", "command": "sh \"<eklenti kökü>/bin/cdiet\" statusline" }
```

ContextDiet `settings.json` dosyanızı yalnızca siz açıkça isterseniz, yedek aldıktan sonra değiştirir
ve var olan bir `statusLine` ayarını sormadan asla değiştirmez.

## Ayarlar

`~/.claude/contextdiet` klasöründe (`config.json`) tutulur; hook'lar ve komutlar aynı klasörü kullanır (`CLAUDE_CONFIG_DIR` ayarlıysa `$CLAUDE_CONFIG_DIR/contextdiet`). `/contextdiet settings ANAHTAR DEĞER` ile değiştirin.

| Anahtar | Varsayılan | Anlamı |
|---------|-----------|--------|
| `compact_threshold` | `60` | Compact uyarısının ve durum satırındaki `/compact` ifadesinin çıkacağı bağlam doluluğu, yüzde (10 ile 95) |
| `task_done_min` | `25` | "Görev bitti" önerisi için en düşük bağlam doluluğu, yüzde (0 ile 95) |
| `warn_min_savings` | `2000` | Oturum açılış satırının çıkması için gereken en düşük olası tasarruf, tur başına token |
| `profile_model` | `sonnet` | Profil ajanı için model takma adı: `haiku`, `sonnet`, `opus` ya da `fable` |
| `context_window` | `200000` | Konuşma kaydından doluluk hesaplanırken kullanılan bağlam penceresi boyutu, token (50000 ile 2000000) |
| `lang` | `auto` | `en`, `tr` ya da `auto` (önce `CONTEXTDIET_LANG` değişkeni, sonra sistem dili) |

## Rakamlar nasıl tahmin edilir

- Token tahmini `ceil(karakter sayısı / 3,5)`'tir; karakterler Unicode karakter olarak sayılır. Bu
  bir yaklaşık kuraldır, gerçek bir tokenizer değildir ve her öğe için aynıdır; bu yüzden her
  rakam `≈` ile gösterilir.
- Skill'lerde yalnızca Claude Code'un skill listesine koyduğu metin (ad ve açıklama) sayılır. Bir
  eklenti, içindeki skill'lerin toplamıdır. `CLAUDE.md` gibi bellek dosyaları tüm metniyle sayılır.
- Sabit yük; etkin eklentilerin, eklentiye ait olmayan skill'lerin ve bellek dosyalarının toplamıdır.
  Eklenti içindeki skill'ler iki kez sayılmaz.
- Compact uyarılarındaki bağlam doluluğu, oturum kaydındaki son yanıtın girdi, önbellek ve çıktı
  token'larının, durum satırının son bildirdiği bağlam penceresi boyutuna (o zamana kadar
  `context_window` ayarına) bölünmesiyle bulunur. Uyarı varsaydığı pencereyi belirtir, örneğin
  "≈%60, 200k pencere". Durum satırı ise Claude Code'un doğrudan verdiği rakamları kullanır.
- Eklenti komutları, ajanları ve hook çıktıları sayılmaz; bu yüzden sabit yük biraz düşük
  gösterilir.
- Öneriler projenin kendisinden (programlama dilleri ve `Cargo.toml`, `composer.json` gibi manifest
  dosyaları) ve ad ile açıklamalar üzerindeki basit, bütün sözcük eşleşmesi kurallarından gelir. Bunlar
  öneridir: evet demeden önce planı okuyun.

## ContextDiet neleri yapamaz, neleri göremez

- **Eklenti skill'leri tek tek kapatılamaz.** Claude Code'un `skillOverrides` ayarı eklentilerden
  gelen skill'lere uygulanmaz. Tek yol eklentinin tamamını bu proje için devre dışı bırakmaktır;
  ContextDiet de bunu yapar.
- **MCP araç tanımları ölçülmez.** Claude Code bunları genellikle araç araması üzerinden ihtiyaç
  anında yükler ve boyutları sunucu çalıştırılmadan bilinemez; bağlı bir sunucunun gerçek maliyeti
  rakamlara girmez. ContextDiet projenin
  `.mcp.json` dosyasındaki sunucuları kapatabilir. Başka yerde (örneğin `~/.claude.json`) tanımlı
  sunuculara dokunmaz; onlar için `/mcp` kullanın.
- **Claude Code'un gerçekte ne yüklediğini göremez.** Ayarları ve dosyaları okur, Claude Code'un
  belleğini değil. `apply` sonrasında `/context` ile kontrol edin.
- **Kuruluşunuzun zorunlu kıldığı eklentiler kapatılamaz**; ContextDiet onlara dokunmaz.
- **Değişiklikler yeni oturumda** ya da `/reload-plugins` sonrasında geçerli olur.
- **Windows'ta Git for Windows gerekir.** Hook'lar ve başlatıcı `sh` üzerinden çalışır.
- Bunlar ölçüm değil tahmindir. Gerçek tasarrufunuz kurulumunuza bağlıdır ve zaten sade bir kurulumda
  küçük olabilir.

## Claude uygulaması yardımcısı

`contextdiet-app`, Claude uygulaması (sohbet ve Cowork) için yalnızca skill içeren bir eklentidir.
`context-diet` adlı tek bir skill'i vardır ve şunları yapar:

- yapıştırdığınız `/context` dökümünü okur,
- her turda yeniden okunanın ne olduğunu söyler,
- kapatabileceğiniz şeyleri, en çok beş öneriyle ve her biri için tur başına `≈` token ile sıralar,
- ne zaman compact yapmanız ya da yeni bir sohbet açmanız gerektiğini söyler ve yeni sohbet için kısa
  bir devir notu önerir.

**Kurulum.**

- Claude uygulamasında: Customize > Plugins bölümünden `hytztrk-ux/contextdiet` GitHub deposunu
  marketplace olarak ekleyin, sonra `contextdiet-app` eklentisini kurun.
- Claude Code'da: `/plugin install contextdiet-app@contextdiet`.

**Kullanım.** `/context` yazın, çıktıyı sohbete yapıştırın ve "neyi kapatmalıyım?" diye sorun.

**Sınırları.**

- Yalnızca siz isteyince çalışır. Oturumunuzu izlemez, kendiliğinden uyarmaz.
- Hiçbir şeyi kendisi kapatamaz. Yalnızca önerir; ayarları siz değiştirirsiniz.
- Claude uygulamasında eklentiler Customize > Plugins altında eklenir ve bir projeye değil hesabınıza
  aittir; bu yüzden orada kapattığınız şey hesabın tamamında geçerli olur.
- Yenidir ve henüz gerçek kullanıcılarla denenmedi. Geliştiriciler Claude uygulamasındaki kurulum
  yolunu henüz doğrulamadı; yukarıdaki adımlar uygulamanızın sürümünde farklı olabilir.

## Ölçülen sonuçlar

Şu ana kadarki tek ölçümler bunlardır; geliştiricinin kendi bilgisayarında, 4 Aralık 2026'da
alındı. Tek bir kurulumu anlatırlar, sizinkiyle ilgili hiçbir şey söylemezler.

- **Windows'ta Claude Code 2.1.332, tek bir Rust projesi.** Sabit skill ve eklenti listesi yükü, 3
  etkin eklentide tur başına ≈1.171 token oldu. 10 MCP sunucusu ölçülmedi. ContextDiet kapatılacak
  bir şey önermedi.
- **Uzun bir Claude uygulaması oturumunun `/context` dökümü (1M bağlamlı model).** Tur başına 174,6k
  token: sistem istemi 73,4k (%42), yüklü MCP araç tanımları 40,7k (%23), mesajlar 39,4k (%23),
  skill'ler 10,5k (%6; bunun ≈5k'sı geliştiricinin kendi eklentileri), diğer sistem araçları ≈10,5k
  (%6). Ayrıca ≈82k token'lık araç tanımı ertelenmişti ve bağlamda değildi.

**Çıkarım.** Bu kurulumda skill listeleri küçük bir paydı. Büyük maliyetler sabit sistem istemi,
yüklü araç tanımları ve hepsinden çok uzun bir oturumdaki tur sayısıydı; çünkü her tur her şeyi
yeniden okur. Dolayısıyla burada ContextDiet'in en yararlı yanları, eklenti kapatmak değil, compact
ve yeni sohbet hatırlatmaları ile yükün nerede olduğunu görmek. Başka kurulumlarda sonuçlar farklı
olabilir; kendinizinkini ölçün.

## Yol haritası

Planlanıyor, henüz yok. Bkz.
[v0.2 tasarımı](docs/superpowers/specs/2026-12-04-contextdiet-v0.2-design.md).

- Yerel oturum kayıtlarından kullanım dökümü.
- Durum satırında canlı oturum maliyeti.
- MCP araç tanımlarının ölçümü.

## Nasıl çalışır

```mermaid
flowchart LR
    S[ayarlar, eklenti önbelleği,<br/>skill'ler, .mcp.json, CLAUDE.md] --> B[contextdiet programı<br/>yalnızca okuyan tarama]
    B --> R[rapor ve kurallar]
    R -->|apply, onayınızdan sonra| T[yedek, ardından atomik yazma:<br/>.claude/settings.local.json]
    T -->|undo| S
    H[hook'lar: oturum açılışı, stop] --> B
    L[durum satırı] --> B
```

Tek bir Rust programı; ağ kodu yok, Rust crate'leri dışında bağımlılık yok. Eklenti yalnızca ince bir
sarmalayıcıdır: bir komut, iki hook, bir yardımcı ajan ve platformunuza uygun programı başlatan bir
başlatıcı betik (`plugin/bin/cdiet`).

## Gizlilik ve güvenlik

- **Tamamen çevrimdışı.** Program hiçbir ağ bağlantısı açmaz; telemetri yoktur.
- **Yalnızca birkaç dosya yazar:** projenin `.claude/settings.local.json` dosyası (eklenti
  `enabledPlugins`, skill `skillOverrides`, `disabledMcpjsonServers`), `.claude/contextdiet.local.json`
  içindeki profil (`--share` ile `.claude/contextdiet.json`), `.claude/contextdiet-backups/` içindeki
  yedekler ve `~/.claude/contextdiet` içindeki kendi küçük ayar ve durum dosyaları.
- **Skill'lerinizi, eklentilerinizi ya da `CLAUDE.md` dosyanızı asla taşımaz, silmez, yeniden
  adlandırmaz veya düzenlemez.**
- **Her ayar yazmasından önce yedek alınır** ve yazma atomiktir (geçici dosya, sonra yeniden adlandırma). Yedek klasöründe `*` içeren bir `.gitignore` bulunur, çünkü yedekler ayarlarınızdaki gizli bilgileri içerebilir.
  Ayar dosyanızdaki bilinmeyen anahtarlar ve sıraları korunur.
- **`/contextdiet undo` dosyayı** son `apply` öncesindeki haline döndürür. Yedekler saklanır.

## Gereksinimler

- Eklenti desteği olan Claude Code.
- Linux (x64, arm64), macOS (Intel, Apple Silicon) ya da Git for Windows kurulu Windows (x64).
- Kaynaktan derlemek için: Rust 1.88 ya da daha yenisi.

## Kaynaktan derleme

```sh
git clone https://github.com/hytztrk-ux/contextdiet
cd contextdiet
cargo build --release
./target/release/contextdiet scan
```

Eklentiyi bir kopyadan denemek için derlenen programı `plugin/bin/<os>-<arch>/contextdiet` yoluna
kopyalayın (örneğin `linux-x64`, `macos-arm64`, `windows-x64`; Windows'ta `.exe` ile) ve
`claude --plugin-dir ./plugin` ile başlatın. Sürüm dosyalarını `release` iş akışı beş hedef için
derler ve `release` dalında yayımlar; `/plugin install` bu dalı kullanır.

## Katkıda bulunma

Hata bildirimlerine, fikirlere ve pull request'lere açığız; lütfen önce
[CONTRIBUTING.md](CONTRIBUTING.md) dosyasını okuyun. Issue ve pull request'leri Türkçe ya da
İngilizce yazabilirsiniz.

## Lisans

[MIT](LICENSE) © 2026 Hayati Öztürk

---

<p align="center"><sub><a href="https://nexnexus.com">NEXNEXUS</a> bünyesinde geliştirilip sürdürülüyor.</sub></p>
