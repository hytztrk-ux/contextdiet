# ContextDiet v0.2 — Tasarım (taslak, onay bekliyor)

Tarih: 2026-12-04 · Sahibi: Hayati Öztürk

## Neden

v0.1.0 gerçek kurulumda ölçüldü (Hayati'nin makinesi, 2026-12-04):
- Claude Code'da RustCop projesinde skill/eklenti listesi sabit yükü ≈1.171 token/tur; kapatma önerisi 0.
- Bir oturumun `/context` dökümü: 174,6k token/tur = sistem talimatı 73,4k (%42), yüklü MCP araç
  tanımları 40,7k (%23), konuşma 39,4k (%23), skill listesi 10,5k (%6; kullanıcının eklentileri ≈5k).
Sonuç: skill listesi küçük kalem. Asıl maliyet (1) uzun oturum × tur sayısı, (2) MCP araç tanımları.
v0.2 emeği oraya taşır. Hayati üç özelliği de istedi (2026-12-04).

## Doğrulanan gerçek (Hayati'nin makinesi, Claude Code 2.1.332)

- Oturum kayıtları: `~/.claude/projects/<proje-slug>/*.jsonl` (874 dosya, 1,2 GB, 6 proje).
- Asistan satırı: `type`, `timestamp`, `sessionId`, `cwd`, `isSidechain`, `requestId`,
  `message.model`, `message.usage{input_tokens, cache_creation_input_tokens,
  cache_read_input_tokens, output_tokens, cache_creation{ephemeral_1h_input_tokens,
  ephemeral_5m_input_tokens}}`. v0.1'de varsayılan alan adları doğru çıktı.
- Kayıtta ayrıca `skill_listing`, `deferred_tools_delta`, `mcp_instructions_delta`,
  `api-request-shape`, `hook_system_message` satır tipleri var (içerikleri henüz incelenmedi).
- Kullanıcının zaten kendi durum satırı var (`ai-pulse-statusline.mjs`): ContextDiet durum satırını
  asla değiştirmemeli; yalnızca mevcut satıra eklenebilecek bir parça sunmalı.

## Üç özellik

### 1. Kota dökümü — `contextdiet usage` / `/contextdiet usage`
Yerel oturum kayıtlarını tarar, token harcamasını döker: son 7 gün (varsayılan; `--days N`),
projeye, güne, modele ve oturuma göre; en pahalı 10 oturum; her oturum için tur sayısı, ortalama
bağlam boyutu, önbellekten okunan / yeni yazılan / çıktı ayrımı. "Kotayı ne yedi" sorusunun cevabı.
- Aynı `requestId` iki kez sayılmaz. Alt ajan (sidechain) satırları ayrı kalem olarak gösterilir.
- Ağırlıklı toplam: girdi, önbellek yazma, önbellek okuma ve çıktı ayrı ayrı gösterilir; tek bir
  "maliyet" rakamı yalnızca açıkça "yaklaşık ağırlıklı" etiketiyle ve ağırlıklar README'de yazılı
  olarak verilir. Kota yüzdesi iddia edilmez (Anthropic haftalık limiti token olarak yayınlamıyor).
- Performans: 1,2 GB kaydı akışla okur (satır satır, tüm dosyayı belleğe almadan), yalnızca
  `"usage"` içeren satırları ayrıştırır; sonuçları dosya boyutu+değişim zamanına göre veri
  klasöründe önbelleğe alır. Hedef: ilk tam tarama < 15 sn, sonrakiler < 1 sn.
- İçerik okunmaz/gösterilmez: yalnızca sayılar, tarih, proje klasörü, model, oturum başlığı
  (`custom-title` varsa). Çevrimdışı.

### 2. Canlı oturum maliyeti
- `contextdiet statusline` çıktısına ek: bu oturumun şu ana kadarki toplamı ve tur başına şu anki
  bağlam ("oturum ≈2,1M · tur ≈144k"), eşik aşılınca "/compact ≈-X/tur".
- Stop kancası mesajı aynı rakamları kullanır.
- Var olan durum satırını ezmez: `/contextdiet status` mevcut `statusLine` komutunu tespit eder ve
  "ikisini birleştiren sarmalayıcı" seçeneğini yalnızca onayla, yedekli kurar; yoksa parça metnini
  verir.
- Oturum toplamı, kaydın tamamını her seferinde okumadan artımlı tutulur (veri klasöründe oturum
  başına son okunan konum + ara toplam).

### 3. MCP araç tanımı ölçümü ve proje bazında kapatma
- Ölçüm kaynağı sırayla denenir, hiçbiri sunucu başlatmaz, ağ açmaz:
  (a) oturum kayıtlarındaki `api-request-shape` / `deferred_tools_delta` / `mcp_instructions_delta`
  satırları sunucu başına araç sayısı/boyutu veriyorsa oradan; (b) kullanıcı `/context` çıktısını
  yapıştırırsa/dosya verirse onu ayrıştırarak (`contextdiet context-import <dosya>`); (c) hiçbiri
  yoksa "ölçülemedi" denir, tahmin uydurulmaz.
- Rapor: sunucu başına yüklü ve ertelenmiş araç tanımı token'ı, son N oturumda o sunucunun
  araçlarının kaç kez çağrıldığı (kayıttaki `attributionMcpServer` / tool_use adlarından).
- Öneri: bu projede hiç çağrılmamış ve tanımı büyük sunucular. Kapatma yalnızca Claude Code'un
  belgelenmiş proje ayarlarıyla (`disabledMcpjsonServers`; diğer kapsamlar için belgelenmiş anahtar
  doğrulanırsa o) — doğrulanamayan kapsam "elle kapat" talimatıyla gösterilir.

## Hedef dışı
Claude uygulamasının (sohbet) bağlayıcılarını yönetmek; sistem talimatını küçültmek; kota yüzdesi
hesaplamak; MCP sunucusu çalıştırmak.

## Açık noktalar (uygulamadan önce makinede doğrulanacak)
- `api-request-shape`, `deferred_tools_delta`, `skill_listing` satırlarının tam biçimi.
- `hook_system_message` satırı: v0.1 kanca mesajının ekranda görünüp görünmediğinin kanıtı mı?
- `~/.claude.json` içindeki MCP kapatma anahtarları.

## Dürüstlük
README "Ölçülen sonuçlar" bölümü bu belgenin "Neden" kısmındaki gerçek rakamlarla doldurulur;
"skill listesi çoğu kurulumda küçük kalemdir" açıkça yazılır.
