# ContextDiet — Tasarım Dokümanı

Tarih: 2026-12-04 · Sahibi: Hayati Öztürk (hytztrk-ux) · Durum: onaylandı (2026-12-04)

> İsim: ContextDiet (Hayati seçti, 2026-12-04). Depo ve komut adı: `contextdiet`.

## 1. Amaç ve neden

Claude Code kullanıcıları çok sayıda skill, eklenti ve MCP sunucusu yüklüyor. Yüklü her
skill'in adı ve açıklaması, kullanılmasa bile her turda context'e giriyor ve token harcıyor.
Hayati'nin isteği: "Kullanıcı istediği kadar yetenek yüklesin, ama Claude her seferinde
hepsini okumasın; ihtiyaca göre seçilsin."

Claude Code bunun bir kısmını kendisi çözdü (MCP araçları tool search ile ertelenerek
yükleniyor, `/skill-doctor` skill maliyetini gösteriyor, `enabledPlugins` artık
`.claude/settings.local.json` içinde proje bazında çalışıyor). Eksik olan: bunun **tek
adımda, otomatik ve doğrulanarak** yapılması.

Proje açık kaynak olarak GitHub'da (hytztrk-ux) yayınlanacak; herkes kullanabilsin.

## 2. Başarı tanımı (ilk 5 dakika)

Kullanıcı eklentiyi kurar ve:
1. **Ölç:** Tek komutla "her turda şu kadar token sabit gidiyor, en çok yiyen 5 şey bunlar"
   raporunu görür.
2. **Kapat:** Tek onayla bu projede gereksiz olanları kapatır.
3. **Farkı göster:** "Önce X token, şimdi Y token" farkını görür.

Bu üç adımdan biri eksikse kullanıcı bir kere dener ve bırakır.

## 3. Hedefler

- Kurulum yalnızca eklenti olarak: marketplace ekle → `/plugin install`. Ayrı program
  indirme/kurma yok.
- Ölçüm ve uyarı **sıfır token** harcayan, eklentiyle gelen küçük Rust programıyla yapılır.
- Proje bazlı kapatma: değişiklikler projenin `.claude/settings.local.json` dosyasına yazılır
  (git'e gitmez, sadece o kullanıcıyı etkiler). Her değişiklikten önce yedek alınır, tek
  komutla geri alınır.
- **Uyarı:** Oturum açılışında, boşa giden sabit token bir eşiği aşıyorsa tek satırlık bir not:
  "Şunları kapatırsan her turda ~N token kazanırsın — `/contextdiet`". Günde en fazla bir kez,
  aynı proje için aynı öneri tekrarlanmaz.
- **Durum satırı (isteğe bağlı):** Sabit token yükünü gösteren kısa gösterge.
- **Akıllı profil önerisi:** Projeye ilk girildiğinde (profil yoksa), kullanıcı isterse
  bir alt ajan projeye bakıp "bu projede hangi skill/eklenti/MCP lazım" önerisi çıkarır.
  **Hangi modelin karar vereceğini kullanıcı ayarlardan seçer** (haiku / sonnet / opus /
  hesabında varsa fable; Hayati'nin isteği). Sabit sürüm yazılmaz, model takma adları
  kullanılır. Varsayılan: `sonnet` (benim önerim: karar proje başına bir kez verildiği için
  maliyeti düşük, kalitesi önemli).
- **Kararın tutarlılığı (Hayati'nin isteği):** Aynı proje için farklı modeller farklı karar
  verirse sorun olur. Bu yüzden:
  1. Karar bir kez verilir ve projede bir profil dosyasına yazılır; sonraki oturumlar modeli
     tekrar çağırmaz, dosyayı okur. Model değişse bile kayıtlı karar değişmez.
  2. Önce binary kural tabanlı bir ön eleme yapar (dil, framework, manifest dosyaları →
     aday listesi ve "kesin lazım / kesin gereksiz" işaretleri). Model sadece kalan belirsiz
     kalemler için karar verir; böylece modeller arası fark küçülür.
  3. Model yapılandırılmış çıktı verir (kalem + açık/kapalı + tek satır gerekçe); kullanıcı
     onaylamadan hiçbir şey uygulanmaz.
  4. Profil dosyasında kararı hangi modelin verdiği ve tarihi yazılır. Yeniden karar sadece
     kullanıcı `/contextdiet profile --redo` derse alınır.
- Windows, macOS (Intel + Apple Silicon), Linux (x64 + arm64).
- README İngilizce + Türkçe (leafcut gibi).

## 4. Hedef dışı (v1)

- Claude uygulamasındaki (claude.ai / masaüstü sohbet) eklentileri dosyadan yönetmek. Orada
  eklentiler kullanıcının hesabından gelir; v1 sadece Claude Code'u hedefler. Claude Code'a
  claude.ai'den senkronlanan (`@synced`) eklentiler raporda görünür ve proje bazında
  kapatılabilir. Sohbet uygulaması için "rapor + elle kapatma talimatı" v2'ye bırakılır.
- Skill dosyalarının içeriğini düzenlemek, açıklamaları otomatik kısaltmak (başkasının
  dosyasını değiştirmek riskli; v2'de "öneri" olarak gelebilir).
- MCP sunucularına bağlanıp gerçek araç sayısını ölçmek (ağ/süreç başlatma gerektirir).
- Her mesajda araya giren uyarılar (compact uyarısı dahil: eşik başına bir kez).

## 5. Anti-hedefler (çalışsa bile başarısızlık sayılır)

- Eklentinin kendisi kayda değer token harcıyorsa. Hedef: boşta ≤ ~100 token. Skill'ler
  `disable-model-invocation: true` ile Claude'un listesine girmez; sadece kullanıcı komutla
  çağırır.
- Kullanıcının ayarlarını yedeksiz değiştirmek veya geri alınamaz bir şey yapmak.
- Ağ bağlantısı açmak, telemetri göndermek. Program tamamen çevrimdışı çalışır.
- Kullanıcıyı uyarılarla bıktırmak.
- Rapordaki rakamların uydurma/yanıltıcı olması. Tahmin olan her rakam "≈" ile gösterilir ve
  yöntemi README'de açıkça yazılır.

## 6. Kısıtlar ve bilinen gerçekler

- Plugin bileşenleri: skills, commands, agents, hooks, MCP. Hook'lar ve script'ler
  `${CLAUDE_PLUGIN_ROOT}` (sürüme göre değişen kurulum dizini) ve `${CLAUDE_PLUGIN_DATA}`
  (sürümler arası kalıcı veri dizini) değişkenlerini kullanır.
- Claude Code'un yanında Node veya Python kurulu olması garanti değil → mantık derlenmiş
  Rust binary'lerinde. Binary'ler eklenti deposunun içinde gelir (marketplace git kaynağı),
  kullanıcı ayrıca indirmez.
- `enabledPlugins` kaynak önceliği: user < project < local < flag < managed. Proje bazlı
  kapatma için `local` (`.claude/settings.local.json`) kullanılır. Managed ayarla zorunlu
  tutulan eklentiler kapatılamaz; rapor bunu belirtir.
- Bilinen Claude Code hataları: bazı sürümlerde kapatılan eklentinin skill'leri hâlâ listede
  görünebiliyor. Bu yüzden "doğrulama" adımı şart (bkz. 8.4).
- Eklenti açıp kapatmak prompt cache'i geçersiz kılabilir; değişiklik bir sonraki oturumda
  ya da `/reload-plugins` sonrası geçerli olur. Kullanıcıya bu söylenir.
- Rust 1.88+, saf Rust (C bağımlılığı yok), leafcut'taki kurallarla aynı çizgi.

## 7. Yaklaşımlar

| # | Yaklaşım | Artı | Eksi |
|---|---|---|---|
| A | Ayrı indirilen Rust CLI + ince eklenti | Hızlı, kesin | Kullanıcı ayrı program indirmeli — **Hayati reddetti** (benimsenmeyi zorlaştırır) |
| B | Sadece talimat içeren eklenti; işi Claude yapar | En basit, her yerde çalışır | Her tarama token yer, ölçüm tahmini, oturum açılışı uyarısı yapılamaz |
| C | **İçinde Rust binary'leri olan eklenti + nadiren çalışan, modeli ayarlardan seçilen profil ajanı** | Kurulum sadece eklenti; ölçüm/uyarı sıfır token; uyarı ve durum satırı mümkün | Eklenti birkaç MB büyür; her sürümde 5 hedef için derleme (GitHub Actions ile otomatik) |

**Seçilen: C** (Hayati, 2026-12-04). Neden: tek adımlı kurulum + uyarı özelliğinin düzgün
çalışması ancak böyle mümkün; ajan sadece akıl gerektiren tek işte (profil önerisi) ve
nadiren çalışır.

## 8. Nasıl çalışacak

### 8.1 Depo yapısı (öneri)

```
contextdiet/
  .claude-plugin/marketplace.json   # depo aynı zamanda marketplace
  plugin/
    .claude-plugin/plugin.json
    commands/  (veya skills/, disable-model-invocation: true)
      contextdiet.md                   # /contextdiet [scan|apply|undo|status]
    agents/profile-advisor.md        # model: ayarlardan seçilir (varsayılan sonnet)
    hooks/hooks.json                 # SessionStart -> bin/contextdiet hook
    bin/                             # derlenmiş binary'ler + OS seçen başlatıcı
  crates/contextdiet/                  # Rust kaynak kodu
  .github/workflows/ci.yml, release.yml
  README.md, README.tr.md, LICENSE (MIT), CHANGELOG.md, CONTRIBUTING.md
```

### 8.2 Komutlar (kullanıcı yüzü)

- `/contextdiet` (= scan): Rapor. Sabit token yükü toplamı, kaynaklara göre dağılım
  (skill listesi, eklenti başına, MCP sunucuları, CLAUDE.md dosyaları), en çok yiyen 5 kalem,
  her biri için "bu projede son N oturumda kullanıldı mı" bilgisi (varsa), ve öneri listesi.
- `/contextdiet apply`: Öneri listesini gösterir, onay alır, `.claude/settings.local.json`'a
  yazar (`enabledPlugins: false`, skill bazında kapatma, proje MCP sunucuları için kapatma),
  önce yedek alır, sonra önce/sonra farkını gösterir.
- `/contextdiet undo`: Son yedeğe döner.
- `/contextdiet settings`: profil kararını verecek modeli, uyarı eşiğini ve dili ayarlar.
- `/contextdiet profile`: seçilen modelle profil ajanını çağırır; ajan proje dosyalarına (dil, framework,
  manifest dosyaları) bakıp hangi eklenti/skill'lerin bu projeye uygun olduğunu önerir;
  kullanıcı onaylarsa apply ile yazılır.

Komut çıktıları binary'den gelir; Claude'un yapacağı iş çıktıyı göstermek ve onay sormaktır.

### 8.3 Ölçüm

- Taranan yerler: `~/.claude/skills`, proje `.claude/skills`, yüklü eklentiler
  (`~/.claude/plugins/installed_plugins.json`, `cache/`, `synced/`), ayar dosyaları
  (user/project/local `enabledPlugins`, `skillOverrides`), MCP tanımları (`~/.claude.json`,
  `.mcp.json`, eklentilerin MCP tanımları), CLAUDE.md dosyaları.
- Skill listesi maliyeti: her skill için Claude Code'un listeye koyduğu metin (ad +
  açıklama) üzerinden token tahmini. Tahmin yöntemi builder'a bırakıldı (bkz. 9); rapor
  "≈" kullanır.
- MCP: Tool search açıksa araç tanımları ertelendiği için maliyet düşük; rapor bunu belirtir
  ve sunucuyu "açık/kapalı, ertelenmiş mi" olarak gösterir, araç sayısını uydurmaz.
- Kullanım bilgisi: Claude Code oturum kayıtlarından (varsa, yerel dosyalar) hangi skill'in
  hangi projede çağrıldığı. Okunamazsa bu sütun boş kalır.

### 8.4 Doğrulama (farkı göster)

Apply sonrası program aynı ölçümü ayarların yeni hâliyle yeniden hesaplar ve farkı gösterir.
Ek olarak bir sonraki oturum açılışında hook, kapatılması gereken bir eklentinin hâlâ yüklü
olup olmadığını kontrol eder; yüklüyse uyarır ("Claude Code bu ayarı uygulamadı, bilinen
hata olabilir").

### 8.5 Oturum açılışı uyarısı

SessionStart hook'u binary'yi çalıştırır. Binary hızlıca (< 200 ms hedef) ölçer; eşik
aşılmışsa ve bugün bu proje için uyarı verilmemişse tek satırlık not çıkarır, aksi hâlde hiç
çıktı vermez (sıfır token). Durum `${CLAUDE_PLUGIN_DATA}` içinde tutulur. Eşik varsayılanı
builder'ın kararı; kullanıcı değiştirebilir. Profil yoksa uyarı satırı `/contextdiet profile`'ı
da önerir.

### 8.6 Durum satırı

Eklentiler kullanıcının `statusLine` ayarını kendisi değiştirmemeli. `/contextdiet status`
komutu kullanıcıya durum satırına eklenecek tek satırı gösterir ve onay verirse ekler
(yedekli). Varsayılan olarak kapalı.

### 8.6b Uzun oturum / compact uyarısı (Hayati'nin isteği)

Uzun oturumda her yeni mesaj, o ana kadarki bütün konuşmayı yeniden işler; oturum uzadıkça
her mesaj pahalılaşır. Claude Code kendiliğinden compact'ı ancak bağlam neredeyse dolunca
yapar. `/compact` aynı oturumda kalır, konuşmanın yerine özeti koyar; kopyala-yapıştır veya
yeni sohbet gerekmez. Eklenti doğru anda kullanıcıyı uyarır:

1. **Eşik uyarısı:** Bağlam doluluğu **%60**'a ulaşınca (varsayılan; kullanıcı
   `/contextdiet settings` ile değiştirir) "şimdi `/compact` yapsan sonraki her mesaj
   ≈N token daha ucuz olur" der. Aynı oturumda eşik başına bir kez.
2. **"İş bitti" önerisi:** Bir iş tamamlanmış görünüyorsa "bu iş bitmiş gibi, şimdi
   compact yapmak iyi olur" der. Sinyaller (builder seçer, en az biri): görev listesinin
   tamamlanması, commit/PR atılması, testlerin geçmesi. Bağlam küçükse (ör. %25 altı)
   önerilmez.

Uygulama: Hook'lar (ör. `Stop` / `UserPromptSubmit`) binary'yi çalıştırır; binary oturum
kaydındaki (transcript) son kullanım bilgisinden doluluğu hesaplar. Uyarı kullanıcıya
gösterilen mesaj olarak verilir, modelin context'ine eklenmez (sıfır token). Durum satırı
açıksa bağlam yüzdesini de gösterir.

### 8.7 Kontrolden çıkan kararlar (benim kararlarım — Hayati onaylarken kontrol etsin)

1. **Profil yokken öneri nereden gelir?** Binary'nin kurallarından (proje dili/manifest
   dosyaları + yerel oturum kayıtlarındaki kullanım geçmişi), sıfır token. Kullanım geçmişi
   yoksa sadece kurallar kullanılır ve rapor bunu söyler. Profil ajanı zorunlu değil, isteğe
   bağlı iyileştirme. Böylece 5 dakikalık akış ajan çalıştırmadan tamamlanır.
2. **Tek tek kapatılamayan kalemler:** Sadece Claude Code'un ayar dosyalarıyla
   kapatılabilenler kapatılır (`enabledPlugins`, `skillOverrides`, proje MCP ayarları).
   Kullanıcının veya başkasının dosyaları asla taşınmaz/silinmez/yeniden adlandırılmaz. Ayarla
   kapatılamayan kalem raporda "bu projede kapatılamıyor" diye gösterilir ve tasarruf
   rakamına katılmaz.
3. **Profil dosyasının yeri:** Varsayılan olarak projede `.claude/contextdiet.local.json`
   (yerel, git'e gitmez; `.gitignore`'a eklenmesi önerilir). Kullanıcı isterse
   `/contextdiet profile --share` ile ekip için `.claude/contextdiet.json` olarak yazılır.
4. **Sonradan yüklenen skill/eklentiler:** Profil otomatik uygulanmaz; sadece `apply`'a
   girdi olur. Yeni kalemler kurallarla sınıflandırılır ve oturum açılışı uyarısında
   "N yeni kalem var" diye belirtilir. Ajan sadece `--redo` ile yeniden çalışır.
5. **Doğrulamanın sınırı:** Hook ayarları ve eklenti önbelleğini kontrol eder. Claude Code'un
   gerçekte neyi yüklediğini doğrudan göremez. Bu yüzden, mümkünse yerel oturum kayıtlarından
   kapatılan bir skill'in hâlâ listede görünüp görünmediğine bakılır. Göremiyorsa kullanıcıya
   `/context` ile kontrol etmesi söylenir. Bu sınır README'de açıkça yazılır.

### 8.8 Yayın öncesi gerçek test (Hayati ile kararlaştırıldı)

Eklenti önce Hayati'nin kendi bilgisayarında (haftalık kotanın ≈%17'sini eklentilere
harcayan kurulum) denenir. Önce/sonra farkı `/context` ile gerçek rakamlarla ölçülür.
README'ye sadece ölçülen rakamlar yazılır; fark küçük çıkarsa bu açıkça söylenir.

## 9. Builder'a bırakılanlar

- Token tahmin yöntemi (ör. karakter/≈3.5 sezgiseli veya gömülü bir tokenizer
  yaklaşımı) — çevrimdışı ve saf Rust olmak şartıyla.
- Eşik ve günlük uyarı kuralının varsayılan değerleri.
- Komutların skill mi command mı olacağı (boşta token harcamayan hangisiyse).
- Binary'leri depoya koyma şekli (release branch, git LFS yok tercih edilir) ve derleme
  hattı.
- Rapor biçimi (Türkçe/İngilizce dil desteği: sistem diline göre, varsayılan İngilizce).
- Testler: binary'nin ayar birleştirme ve yedek/geri alma mantığı testli olmalı.
