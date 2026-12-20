[English](README.md) | **Türkçe**

# VISF — VI Sex Framework (WIP)

> **Devam Eden Çalışma (WIP):** VISF aktif olarak geliştirilmektedir. Mevcut sürüm **iki oynanabilir kahramanı da (Jason ve Lucia — Jason ↔ Lucia karşılıklı yakınlaşma ve karakteri değiştirilmiş Mandy ile Vicki dahil)**, **yerel Jack of Hearts Striptiz Kulübü İşi** (mesaiye giriş, kullanılabilir sahne, gerçek pirinç direğe oturan 9 direk hareketi, sahne dışındaki bahşiş veren müşteriler, karartmalı 2. kat VIP kabin özel dansları ve VISF mutlu sonları), yerel ret ihtimalleriyle **Kulüp ve Sokak Flörtü ("Rizz")**, **15 güvenli evde gerçek Crib mobilyaları** (yataklar, koltuklar, sandalyeler, masalar ve mutfak tezgâhları), Leonida'nın her yerinde **Halka Açık ve Ara Sokak Duvarları**, **Park Halindeki Arabada Seks ve Açık Kasa Kamyonet Kasaları**, **Pester** (Jason için yapay zekâ portreli **50 kadın** / Lucia için 12 erkek), **Fappages** (Jason için 10 kadın eskort / Lucia için 10 erkek eskort), **Kişiler ve WhatUp!** (Jason için Mandy ve Lucia / Lucia için hikâyeden 6 erkek) ve **15 adet eklenip çıkarılabilir `.panim` paketinde 142 çift animasyon** desteği sunar. **Gelecek güncellemelerde daha fazla partner, hikâye bağlantısı, animasyon paketi ve özelleştirme seçeneği eklenecektir.**
>
> **Uyumluluk Uyarısı:** VISF WIP aşamasındayken diğer modlarla birlikte çalıştırmak hatalara veya çakışmalara yol açabilir. Beklenmedik bir davranışla karşılaşırsanız VISF'i tek başına deneyin veya **Duraklatma Menüsü → Mod Settings** bölümünden diğer modları devre dışı bırakın.

> [!IMPORTANT]
> **Üçüncü Taraf Modlar ve Diğer Çerçeveler İçin Destek Verilmez:** Diğer modlar veya başkalarının çerçeveleri/yükleyicileri için destek ya da uyumluluk **sağlamıyoruz**. Harici modlar veya çerçeveler için destek isteyen issue **açmayın**; bu talepler karşılanmayacaktır.

**VISF (VI Sex Framework)**, **[LarpCity (LARP)](https://github.com/larpcity/larp/releases)** ve **[VODKA](https://github.com/skuza-oss/vodka/releases)** üzerinde çalışan bir Xbox oyunu için yerel çift animasyon ve yakınlaşma çerçevesidir. %100 yerel motor entegrasyonuyla geliştirilmiştir (kayıt dosyasına müdahale yok, harici arayüz katmanı yok, tam klavye, fare ve kontrolcü desteği).

---

## Mevcut Özellikler (v0.1.21-wip)

- **YENİ — Özel SFM Birinci Şahıs POV Paketi (`sfm_pov_pack`, 7 Pozisyon) ve Tüm Paketi Atlama Kısayolları:**
  - Mevcut **14 üçüncü şahıs paketinin** (dokunulmadı) yanına bağımsız bir **7 aşamalı Birinci Şahıs POV paketi** ekler (*SFM Doggy POV, Diz Çökmüş Oral POV, Mating Press POV, Cowgirl POV, Ters Cowgirl POV, Prone Bone POV, Ayakta Arkadan POV*).
  - **Kapsamlı Otomatik POV Kamerası:** `sfm_pov_pack` paketine girildiğinde mevcut üçüncü şahıs kamera modunuz kaydedilir, pozisyona duyarlı **SFM Birinci Şahıs POV** ile üst gövde ve göğüs tüylerinin otomatik gizlenmesi (`BODYUPPERS` + göğüs/vücut tüyleri, görüşü hiç engellemeden temiz biçimde gizlenir) devreye girer. Bu durum 7 POV aşamasında gezinirken sürer; paketten ya da sahneden çıkıldığında üçüncü şahıs kameranız ve üst gövdeniz hemen geri yüklenir.
  - **Anında Tüm Paketi Atlama:** Sahne sırasında istediğiniz an paketler arasında geçiş yapın: klavyede **`\` / `Insert`** (Sonraki Paket) ve **`Delete`** (Önceki Paket), kontrolcüde **`LB + X` / `L1 + Square`** (Sonraki Paket) ve **`LB + A` / `L1 + Cross`** (Önceki Paket). Tümü `intimacy-keys.ini` ve Duraklatma Menüsü → Mod Settings üzerinden özelleştirilebilir.

- **Lucia Ters Eskort / Striptizci Incall Uygulaması ve Daire Müşteri Gösterileri (Lucia, Mandy ve Vicki):**
  - **Ters Fappages İlanı ve Müşteri Talepleri:** Lucia (veya karakteri değiştirilmiş Mandy/Vicki) olarak oynayın ve **Fappages**'i açıp kendi canlı incall ilanınızı yönetin (**Satır 0:** Standart `$250–$450`, VIP High-Roller `$400–$750` veya Duraklatıldı). Ters **WhatUp!** sohbeti üzerinden ödeme yapan **9 erkek müşteriden** birini kabul edin (ortamda gelen müşteri telefon bildirimleriyle birlikte; istediğiniz an **Duraklatma Menüsü → Mod Settings → Intimacy → Lucia Fappages Mode** bölümünden eski `Hire Male Escorts` moduna dönebilirsiniz).
  - **Daire Direk Gösterileri + Canlı 3B Nakit Bahşişler:** Ödeme yapan bir müşteriyle Crosstown'daki striptiz direğinize yaklaşın (`[Y / E] Dance on Pole for Client`). Müşteri `makeitrain` animasyonunu oynar, canlı 3B `anm_paper` uçan dolar banknotları fırlatır, gerçek Cüzdan nakdi olarak bahşiş verir (`+$25–$75`) ve gösteri tamamlandığında (`>= 8s`) rezervasyon ücretinin tamamını öder.
  - **Özel Yer / Twerk ve Striptiz Gösterileri (Her Güvenli Evde Direksiz Çalışır):** Herhangi bir daire veya evde **`[Y / E] Entertain <Name> (Dance / VIP)`** tuşuna (veya **`T`** / **`LB + D-Pad Down`**) basarak canlı 3B nakit bahşiş ve tam ödeme karşılığında özel bir twerk ve striptiz gösterisi yapın. Striptiz direği gerekmez.
  - **Daire Koltuk / Sandalye Kucak Dansları ve Tam VIP Yükseltme:** Ödeme yapan bir müşteriyle herhangi bir güvenli ev koltuğunu veya sandalyesini kullanarak yerel çift `1m_1f` **Özel Kucak Dansı** başlatın (`[Y / E]` Sonraki Hareket, `[X / G]` VIP Mutlu Son `+$250` / Soyunma, `[B]` Bitir ve Parayı Topla) ya da doğrudan **Tam VIP VISF Seansına** geçin (kalıcı gerçek Cüzdan nakdi; **Send Home** ile gönderirken kesinti yok).
- **DualSense Desteği, İtme Etkili Haptik Geri Bildirim ve 4 Seviyeli Kontrolcü Titreşimi:** Yerel DualSense girişi, uyarlanabilir tetikler ve haptik geri bildirim ile Xbox ve PlayStation kontrolcülerinde 4 seviyeli Kontrolcü Titreşimi (`Off / Low / Medium / High`).

- **Yerel Jack of Hearts Striptiz Kulübü İşi (Lucia, Mandy ve Vicki):**
  - **Mesaiye Giriş ve Kıyafet Seçimi:** Lucia (karakteri değiştirilmiş Mandy ve Vicki dahil) olarak **Jack of Hearts**'a girip yerel 3 seçenekli bir pencereyle (**Put on Work Outfit** / **Keep Current Outfit** / **Not Now**) mesaiye başlayın. Vardiyanız boyunca sahnedeki ortam direk dansçıları otomatik olarak kaldırılır, mesaiden çıkarken özgün kıyafetiniz sorunsuz geri yüklenir.
  - **Üzerinde Durulabilen ve Zıplanabilen Sağlam Sahne + Gerçek Pirinç Direğe Oturtma:** Ana Jack of Hearts sahnesini üzerinde durulabilen/zıplanabilen sağlam bir yüzey olarak açar (`ProcessPedBlockingVolumePushOut`, `IsJumpOrClimbBlocked`, `IsPosInRestrictedClimbZone` ve `VolumeLock` sahne zıplama/tırmanma bitleri). Gerçek fiziksel pirinç direk silindirlerini (`<= 0.060 m` yarıçap) ve sahne zemin yüksekliğini tespit edip önbelleğe alır, herhangi bir başlangıç açısından açık zemine yaklaşma yönü seçer ve havada asılı kalma ya da zemine gömülme olmadan **9 zemine oturan yerel düz sahne direk döngüsü** çalıştırır (`[Y / E]` Dans / Sonraki Hareket, `[X / G]` Üstü Çıkar → Çıplak → Geri Yükle, `[B]` Durdur).
  - **Sahne Dışı Müşteriler ve Yerel 3B Nakit Bahşişler:** Yakındaki erkek müşteriler sahne çevresinde toplanır (sahne zeminine çıkmazlar), tezahürat yapar, yerel 3B `anm_paper` uçan dolar banknotları fırlatır ve gerçek kalıcı nakit bahşişleri doğrudan Lucia'nın cüzdanına yatırır.
  - **Özel Danslar ve VISF Mutlu Sonları (2. Kat VIP Kabinleri):** Vardiyadaki herhangi bir müşteriye **Özel Dans** teklif edin. Karartmayla gerçek bir Jack of Hearts 2. kat VIP kabinine ışınlanırsınız. Orada oturan müşteri ve yerel kucak dansı döngüsü vardır; isteğe bağlı **Happy Ending** yükseltmesi doğrudan tam bir VISF çift sahnesine geçirir. **`Leave Private Booth`** ile karartmalı geri dönüşte en son durduğunuz yere dönersiniz.

- **Arabada Seks İyileştirmeleri (Ön Koltuk, Arka Koltuk ve Araba Kaputu):**
  - **Araba Kaputu** hizalaması düzeltildi; Lucia artık aracın kaputunun üzerine düzgün yerleşiyor. Oturan sürücü yerleşimi ile araç başına tavan/ön cam/arka koltuk boşlukları yeniden kalibre edildi; böylece küçük kabinlerde ve arka koltuklarda baş ve uzuvlar temiz biçimde kabinin içinde kalıyor.

- **Jason ↔ Lucia Karşılıklı Yakınlaşma (Doğrudan Yüz Yüze + WhatUp! Kişisi):**
  - Serbest dolaşımda canlı **Lucia**'ya (Jason olarak) veya **Jason**'a (Lucia olarak) güvenli evlerin içinde, mobilyaların yanında veya park halindeki arabaların/duvarların yakınında herhangi bir yerde yaklaşarak anında yerel **`Use <Furniture/Car/Wall> with Lucia/Jason`** ve **`Spend Time With Lucia/Jason`** istemlerini görün.
  - Ayrıca **Lucia**'yı, klon karşıtı canlı kahraman benimseme ve `APPLY_OUTFIT` yeniden giydirme koruması ile Jason'ın yerel **Kişiler** ve **WhatUp!** uygulamalarına ekler. Böylece NPC Lucia/Jason, kıyafetler yanıp sönmeden tamamen soyunmuş kalır ve çıkışta özgün kıyafetlerini tam olarak geri alır.

- **Yerel Ret İhtimali ve Açık Havada Gönderme ile Kulüp ve Sokak Flörtü ("Rizz") (Jason Olarak Serbest Dolaşım):**
  - Vice City kulüplerinde veya sokaklarda herhangi bir yetişkin kadın NPC'ye yaklaşıp yerel **`Flirt`** istemini (`[Y / E]`) görün. Bu istem yerel 3 seçenekli bir pencere açar (**Smooth Talk** / **Ask Her Back to Your Place** / **Never Mind**); yerel ortam konuşma replikleri ve gerçekçi kabul/ret ihtimalleri (kulüplerde sokaktan daha yüksek) vardır.
  - Kabul eden NPC'ler yerel `CPedGroup` grubunuza katılır, 613 girişli kadın baş ten rengi tablosuyla meme uçlarını, areolaları ve beyaz listedeki `fr1` genital bölgesini ten rengine tam eşler, tüm crib mobilyalarıyla, duvarlarla, arabalarla ve kamyonet kasalarıyla çalışır ve yerel **`Send <Name> Home`** ile (iç mekânda veya dışarıda) her yerde gönderilebilir.

- **Lucia Sokak Eskortluğu, Striptiz Direği Dansı ve Sokak Twerk'ü (Lucia, Mandy ve Vicki):**
  - **Yerel Striptiz Direği Dansı:** Gerçek striptiz direklerine (vardiyadayken Jack of Hearts sahne direkleri ve Lucia'nın daire direği dahil) yaklaşarak VI CBBE ve titreşim fiziğiyle yerel `CUiPrompt` kontrollerini kullanın (`[Y / E]` Dans / Sonraki Hareket, `[X / G]` Üstü Çıkar / Çıplak / Geri Yükle, `[B]` Durdur).
  - **Sokak Twerk'ü ve Ücretli Müşteri Alımı (Leonida'daki HERHANGİ Bir Açık Hava Sokağında Çalışır):** Lucia (veya karakteri değiştirilmiş Mandy/Vicki) olarak **açık havada yaya** durun, **aktif bir yoldaşınız olmasın** ve yakında yol trafiği ya da park halinde bir araba bulunsun (`~10–48 m`). Ardından klavyede **`T`** tuşuna *(`Shift` / `Ctrl` / `Alt` tuşlarını bırakın)* ya da kontrolcüde **`LB + D-Pad Down`** düğmelerine basın *(**VI OBody** de çalıştırıyorsanız OBody varsayılan olarak `LB + D-Pad Down` kullandığından onu Mod Settings'ten yeniden atayın)*. Not: Bu, **Lucia Emotes** çarkından ayrıdır (`EMOTES` sekmesi yalnızca tek kişilik emote oynatır; ücretli sokak müşterilerini çağırmak için **`T`** / **`LB + D-Pad Down`** kullanın).
  - **Müşteri Akışı ve Kontroller:** Twerk yaparken **`[Y / E]`** *Sonraki Twerk Stili*, **`[X / G]`** *Üstü Çıkar / Çıplak / Geri Yükle* veya **`[B]`** *Twerk'ü Durdur* kullanın. Bir erkek sürücü sizi fark ettiğinde kenara çeker, araçtan iner ve yanınıza yürür. Pazarlık için **`[Y / E]`** tuşuna basın (**`$200`** Kıyafetle / **`$350`** Çıplak, oyunun yerel seçim penceresi üzerinden) veya onu kovmak için **`[X / G]`** tuşuna basın. Ardından yolcu koltuğuna binmek için **`[Y / E]`** tuşuna basın; müşteri sizi ıssız bir yere götürür (ya da istediğiniz an **`[X / G]`** *Tell Client to Park Here* ile park ettirin).
  - **Ücretsiz Alanda Araba, Kaput, Duvar ve Sokak Seansları + Gerçek Ödeme:** Aracı ıssız yere park ettiğinizde seansı araçta başlatın (**`[X / G]`** Ön Koltuk, **`[B]`** Arka Koltuk / Kamyonet Kasası) **veya** arabadan inin; müşteri yaya olarak sizi takip eder (`CPedGroup`) ve ücretli **Araba Kaputu / Bagaj / Kamyonet Kasası / Yan**, **Duvar** ya da açık **Sokak** sahneleri (`[Y / E]`) başlar. Tamamlandığında gerçek kalıcı nakit (`+$200` / `+$350`) yatırılır.

- **Oynanabilir Lucia Kahramanı Desteği (Karakteri Değiştirilmiş Mandy ve Vicki Dahil):**
  - Otomatik kahraman geçişiyle tam **Lucia** oynanabilirlik desteği: Lucia olarak oynarken **Kişiler ve WhatUp!** 6 hikâye erkek kişisini açar (*Dre'Quan, Boobie Ike, Brian Heder, Raul Bautista, Cal Hampton, Real Dimez*), **Fappages** 10 erkekli Erkek Sürümüne, **Pester** ise 12 erkekli listeye geçer (Eşleşme ekranında `CONTACT_LUCIA` ile).
  - Ten rengine eşlenen `mr1` erkek NPC genital bölgesi (Beyaz, Koyu Kahverengi/Siyah, Zeytin/Latin, Açık/Asyalı), 6 kemikli ereksiyon pozu, 42 yuvalı tam soyunma, erkekten kadına cunnilingus/yüze oturma/69 oral takibi, **5 yeni Lucia paketi (46 pozisyon → 14 pakette toplam 135)**, tüm **15 güvenli ev** + çok katlı varış, gerçek yerel `REL_PLAYER_ALLY` + `CPedGroup` yoldaş yapay zekâsı ve karakteri değiştirilmiş **Mandy** (`0x1EE1_EFB2` / `0x768F_20FB`) ile **Vicki** (`0x0D0F_4C0D` / sahne göğsü) anatomisinin otomatik algılanması.

- **Özelleştirilebilir Klavye+Fare ve Kontrolcü Tuş Atamaları (`intimacy-keys.ini`):**
  - **`intimacy-keys.ini`** dosyasında, **Duraklatma Menüsü → Mod Settings → Intimacy** içinde (**`INTIMACY`**, **`CONTROLLER KEYBINDS`** ve **`KEYBOARD & MOUSE KEYBINDS`** bölümlerine ayrılmış) ya da **BBC Mod Manager v0.3.20+** ile (canlı tuş/kombinasyon/fare/tekerlek/kontrolcü yakalama ve tek tıkla hazır ayarlar: `Default`, `TKL / 60%`, `VODKA-Safe`, `VODKA + TKL` ve standart/değiştirilmiş kontrolcü değiştiricileri) düzenlenebilen, ~1,5 saniyede canlı yeniden yüklenen tam tuş atamaları.
  - Tek tuşları, 2 girişli KB+M kombinasyonlarını (`Ctrl+E`, `Alt+WheelUp`), fare düğmelerini (`LMB`/`RMB`/`MMB`/`Mouse4`/`Mouse5`), kaydırma tekerleğini (`WheelUp`/`WheelDown`), isteğe bağlı `kb_move_mod` ile basılı tutarak taşıma/döndürmeyi ve isteğe bağlı 2 düğmeli kontrolcü kombinasyonlarını (`LB+Y`, `LT+X`, `L3+Y` ve PlayStation takma adları) destekler.
  - **Cihaza Duyarlı Yerel `CUiPrompt` Tuş Simgeleri ve Flag 13 Birlikte Çalışması:** Etkin `bindings.ini` (VODKA) / `controls.ini` (LARP) dosyanızı okuyarak crib istemlerinde sahte köşeli parantez metni olmadan gerçek yerel tuş simgeleri (`(Ctrl) (E)`, `(Ctrl) (R)`, `(F)`, `(Space)`) gösterir. Cihaz değiştirdikçe KB+M tuş simgeleri ile kontrolcü simgeleri arasında canlı geçiş yapar; ayrıca yerel sahne içi oynanış kontrol kilidi vardır (`CControlMgr::UpdateIdleCheck`).

- **Yerel Çift Animasyon Motoru (`mods/intimacy`):**
  - Canlı çalışma zamanı iskelet poz sürücüsü (`crSkeleton::PoseAndUpdateFused`), yumuşak çapraz geçişli aşama değişimleri, oynatma hızı kontrolü ve canlı aktör hizalama ayarı.
  - Gerçek zamanlı 3B yay-sönümleyici **göğüs ve kalça titreşim fiziği** (`SEC_L/R_Full_Breast`, `MH_L/R_Butt`, `BM_pelvisRear`) ve **erkek genital iskelet pozlaması** (`MH_C_PenisBase..Tip`).
  - Dinamik **FaceEngine yüz ifadeleri** (bakış yönü, göz kapakları, ağız/çene, oral sırasında ağız kilidi) ve **yerel oyun içi VOFX ses efektleri**.
  - Fareyi girişimsiz paylaşan (hem LARP hem de VODKA'nın nişan alma iş parçacığıyla uyumlu) **Sahne Yörünge ve POV Kamerası** (`Game`, `Free Orbit`, `Jason POV`, `Partner POV`, `Cinematic Close-Up`).
  - **Tüm Sahneyi Konumlandırma ve Temiz HUD:** Her iki aktörü birlikte mobilyalardan/duvarlardan temiz biçimde uzaklaştırmak için taşıyın, yükseltin ve döndürün; kontrolcüde (`RB` + çubuklar/D-Pad) veya klavyede (`Numpad`), otomatik `WorldProbe` zemin/duvar sınırı boşluğu ve yatış aşaması zemin yükseltmesi, dengelenmiş SMH/SecMo saç fiziği ve temiz bir HUD için **Mod Settings → Intimacy** içinde **Sahne Durum Bildirimleri** anahtarı.
  - **Atomik kıyafet çıkarma ve geri giydirme:** Aktörleri sahneler için temiz biçimde soyar, çıkışta giyilen her parçayı atomik olarak geri yükler.
  - **15 Dahili, Eklenip Çıkarılabilir `.panim` Animasyon Paketi (142 Pozisyon):**
    - `sfm_pov_pack` — otomatik kapsamlı SFM POV kamerası ve üst gövde/göğüs tüyü gizlemeyle 7 özel Birinci Şahıs SFM POV pozisyonu (Doggy POV, Diz Çökmüş Oral POV, Mating Press POV, Cowgirl POV, Ters Cowgirl POV, Prone Bone POV, Ayakta Arkadan POV)
    - `lucia_pleasure_bed` — 14 kadın hazzı yatak pozisyonu (Öpüşme ve Göğüs Okşama, Klitoris/Meme Ucu Ön Sevişmesi, Parmaklama, Cunnilingus, Yüze Oturma, Cowgirl, Misyoner, Kaşık, Taşıma)
    - `lucia_femdom_riding` — 12 femdom ve üzerine binme yatak pozisyonu (Yüze oturma serisi, Dominant 69, Femdom Cowgirl, Ters Cowgirl, Amazon)
    - `lucia_furniture_pleasure` — 8 koltuk ve sandalye haz pozisyonu (Koltukta Cunnilingus, Femdom Üzerine Binme, Ters Cowgirl, Sandalyede Kucak Üstü Binme)
    - `lucia_table_pleasure` — 6 masa ve tezgâh haz pozisyonu (Masada Cunnilingus, Masa Üstü Binme ve Penetrasyon)
    - `lucia_wall_pleasure` — 6 duvar haz pozisyonu (Sıkıştırarak Taşıma, Duvarda Cunnilingus, Duvarda Penetrasyon)
    - `mandy_bedroom_core` — 11 pozisyon (Ayakta Öpüşme ve Ön Sevişme, Diz Çökmüş Oral, Misyoner Yavaş/Hızlı, Mating Press, Cowgirl, Ters Cowgirl, Doggystyle Yavaş/Hızlı, Kaşık, Ayakta Yüz Yüze)
    - `billyy_extended` — 8 genişletilmiş pozisyon (Lotus, Yan Yana, Yüzüstü, Ayakta Arkadan, 69, Yatarak Oral, Cunnilingus, Amazon)
    - `crib_bed_extra` — 10 yatak ve kamyonet kasası pozisyonu (Yatak Kenarında Ön Sevişme/Oral/Penetrasyon, Cunnilingus, 69, Göğüs Arası, Misyoner, Yatmadan Önce Çiftleşme)
    - `crib_couch` — 10 koltuk ve kanepe pozisyonu (Kanepede Oral, Cowgirl Yavaş/Hızlı, Ters Cowgirl, Bacak Kaldırarak Binme, Koltukta Arkadan, Oturarak, Yan, Kucak Üstü Binme)
    - `crib_chair` — 10 sandalye pozisyonu (Oturarak Oral, Deepthroat, Diz Çökmüş Oral, Cowgirl, Arkaya Yaslanma, Çömelerek Binme, Ters Cowgirl, Öne Eğilmiş, Misyoner, Kucakta Cowgirl)
    - `crib_table` — 12 masa, tezgâh, araba kaputu ve bagaj pozisyonu (Masa Kenarında Oral/Deepthroat, Öne Eğilmiş, Arkadan, Misyoner, Bacak Kaldırarak, Arkaya Yaslanmış, Wheelbarrow, Tezgâhta Seks, Masa Üstü Misyoner)
    - `public_wall` — 12 halka açık/ara sokak duvarı ve araba yanı pozisyonu (Duvarda Diz Çökmüş Oral, Deepthroat, Arkadan, Öne Eğilmiş, Sıkıştırılıp Kaldırılmış, Bacak Üstünde Taşıma, Ayakta Bacak Kaldırarak, Diz Çökmüş Arkadan, Yüz Yüze, Arkadan Sıkıştırma, Baştan Çıkarma)
    - `car_front` — 8 oturarak ön koltuk kabin pozisyonu (Diz Çökmüş Oral, Eğilerek Oral, El ile ve Yalama, Oturarak Binme, Kucak Üstü Binme, Cowgirl, Arkaya Yaslanarak Binme, Ters Cowgirl)
    - `car_rear` — 8 oturarak arka koltuk pozisyonu (Oral, Diz Çökmüş Oral, Cowgirl, Alçak Kucak Üstü Binme, Arkaya Yaslanarak Binme, Yakın Oturuş, Yan, Koltukta Binme)
- **Gerçek Crib Mobilyaları, Halka Açık Duvarlar ve Park Halindeki Arabada Seks (Tüm Takip Eden Yoldaşlarla):**
  - **Crib Mobilyaları:** Takip eden herhangi bir yoldaşla (Mandy, Fappages eskortları veya Pester buluşmaları) güvenli evlerdeki gerçek yataklara, koltuklara, sandalyelere, masalara veya mutfak tezgâhlarına yaklaşarak yerel **`Use Bed / Couch / Chair / Table / Counter with <Name>`** istemlerini (`[Y / E]`) görün; bunlar `CObjectPool` + `CBuildingPool` + `WorldProbe` ile doğrulanır.
  - **Halka Açık ve Ara Sokak Duvarları:** Takip eden bir yoldaşla Leonida'nın herhangi bir yerinde gerçek bir dikey duvara yaslanarak **`Use Wall with <Name>`** (`[Y / E]`) seçeneğine ulaşın.
  - **Park Halindeki Arabada Seks ve Açık Kasa Kamyonet Kasaları:** Yoldaşınızla park halindeki herhangi bir arabada tamamen durduğunuzda **`[X / G]` Use Front Seat** ve **`[B]` Use Backseat** (sedan/SUV/minibüs) ya da **`[B]` Use Truck Bed** (açık kasalı kamyonetler; tam Yatak pozları doğrudan kamyonet kasasının üzerinde kullanılır) seçenekleri çıkar. Araçlara binip inmek için **`[Y]`** %100 serbest kalır. Park halindeki aracın yanında yaya olarak **`[X / G]`** tuşuyla **`Use Car Hood`**, **`Use Car Trunk`**, **`Use Truck Bed`** veya **`Use Car Side`** seçilebilir.
- **Pester — Yerel Oyun İçi Flört Uygulaması / Tinder Parodisi (Jason Olarak Serbest Dolaşım):**
  - Jason'ın akıllı telefonuna, **Fappages** ve **WhatUp!**'ın yanına, oyunun gerçek `app_dating` (`UiDatingApp`) DataModel'i ve ekranlarını kullanarak yerel bir **`Pester`** uygulama kutucuğu (özel parlak mercan/pembe Tinder alevi simgesiyle) ve ana ekran afişi ekler.
  - Özel fotogerçekçi `512×1024` Vice City profil fotoğrafları, biyografiler ve gerçek Vice City buluşma noktalarıyla (*Ajax Gym, Venus Fitness, Zenith Gym, Dynamix Fitness, Ocean Beach, Jack of Hearts, Delights, Vice City gece hayatı mekânları*) **50 seçilmiş eşsiz Vice City kadınını** kaydırın (17 Spor Salonu ve Antrenman + 3 Ocean Beach bikinili + **14 Day Release** `bil_fun` + **16 Vice City Kulüp ve Gece Hayatı** kadını; Fappages ile hiç tekrar yok).
  - **Beğenmeme** 50 profilin tamamında kimseyi kaldırmadan kesintisiz döner (Pester'da %0 ret); **Beğenme** oyunun yerel **"IT'S A MATCH!"** ekranını (`SCRN_App_Dating_Match`) açar; Jason'ın avatarı kadının fotoğrafının yanında görünür ve yerel **`Message <Name> on WhatUp!`** istemi çıkar.
  - **Ücretsiz (`$0`) WhatUp! buluşma devri** kadının gerçek oyun içi 3B pedini (`model_key` + spor salonu/plaj `outfit_id`) Vice City'deki spor salonunda ya da plajda buluşması veya doğrudan Jason'ın crib'ine yürümesi için yönlendirir; ten rengine eşlenen meme uçları, areolalar ve beyaz listedeki `FEM_GENITALS` ile birlikte gelir.
- **Fappages — Yerel Akıllı Telefon Backpages Parodisi Uygulaması (Jason Olarak Serbest Dolaşım):**
  - Jason'ın akıllı telefon ana ekranına tam klavye, fare ve kontrolcü desteğiyle yerel bir **`Fappages`** uygulama kutucuğu (özel neon macenta/mor `"FP"` + kalp simgesiyle) ve afiş ekler.
  - Yerel oyun içi portreler, ilanlar ve gerçek bir **WhatUp!** rezervasyon sohbetini açan yerel **`Text <Name> to Book ($...)`** istemiyle **10 Vice City eskortuna** (*Pricilla Pace, MonaLi$a, Vicki, Lexi, Zaria, Vanessa, Jada, Malena, Nicole, Serena*) göz atın.
  - Eskortlar Jason'ın crib'ine yürür (ya da alma için kendi kulüplerinde buluşur), ten rengine eşlenen meme uçları, areolalar ve kadın genital bölgesi taşır; eve gönderildiklerinde ilan edilen ücretleri Jason'ın gerçek nakit cüzdanından düşülür.
- **Mandy — *Pipework* (`COM_KBOS_NEIGHB`) Görev Bağlantısı:**
  - Mandy'nin lavabosunu tamir ettikten sonra Jason'ın onu reddetmesi yerine Mandy ile kalmak için yerel bir oyun içi seçim penceresi sunar, bitince kontrolü görevin devamına sorunsuz biçimde geri verir.
- **Mandy — Yerel Akıllı Telefon Kişileri ve WhatUp! Bootycall (Pipework Sonrası Serbest Dolaşım):**
  - Jason olarak oynarken *Pipework* (`COM_KBOS_NEIGHB`) tamamlandıktan sonra otomatik açılır (Pipework öncesi kayıtlarda gizli kalır).
  - **Mandy**'yi stok `CONTACT_MANDY` avatarı, yerel yazıyor göstergesi, yanıt ve `Text_Alert` sesiyle Jason'ın **Kişiler** ve **WhatUp!** uygulamalarına yerel olarak ekler.
  - **Mod A (Evden Uzakta):** Mandy'yi GPS rotasıyla Key Lento'daki evinin dışında doğurur; arabayla gidip alın. Mandy, Jason'ın yerel `CPedGroup` yoldaş yapay zekâsına katılır, araçlara doğal biçimde biner ve sizi eve kadar takip eder.
  - **Mod B (Jason'ın Crib'inde):** Mandy yerel navmesh ile yaklaşık 5 saniyede merdivenlerden çıkıp güverteye/eve yürür.
  - **Yerel Güvenli Ev İstemleri:** Herhangi bir güvenli evde Mandy'nin (veya herhangi bir Pester / Fappages yoldaşının) yanında yürürken, görüntülenen yerel istem tuşuna/düğmesine basın (*Spend Time With <Name>* için ör. **`F` / `E` / `Y`**, *Send <Name> Home* için **`B` / `MOUSE3` / `X`**; özel `controls.ini`, Xbox veya DualSense düzenlerine otomatik uyar). İstemler araçların içinde gizlenir; böylece `F`/`Y` arabalardan temiz biçimde çıkmayı sağlar.

---

## Tek Seferlik Doku Yamaları (Tek Tık — Hiçbir Oyun Dosyası Dağıtılmaz)

Her iki doku yaması da yalnızca yerel Xbox oyunu dosyalarınızdaki belirli kullanılmayan/hedef parçaları değiştirir, otomatik olarak bir `.bbc-orig` yedeği kaydeder ve istediğiniz an tek tıkla %100 stok duruma geri alınabilir.

### 1. Pester ve Fappages Arayüz Görseli Yaması (50 Yapay Zekâ Profil Portresi + Özel Telefon Uygulama Simgeleri)
- Stok oyundaki `data\ttdb\ui\ttdb_ui.ttpf` dosyası, Pester'ın 50 özel yapay zekâ profil portresini ya da özel yuvarlak Pester (alev) ve Fappages (`"FP"`) ana ekran simgelerini içermez.
- **`Pester-UI-Patcher.exe`** dosyasını (**[Releases](../../releases)** sayfasındaki `v0.2.0`) çalıştırın **veya** **[BBC Mod Manager](https://github.com/fxceless/bbc-mods/releases)** (`v0.3.42+`) içinde **Mods → VISF (VI Sex Framework — WIP)** bölümünü açıp **Apply Pester & Fappages UI Art Patch** düğmesine tıklayın:
  1. Önce Xbox oyununu / VODKA'yı / LARP'ı kapatın.
  2. **Apply**'a tıklayın (yaklaşık 0,5 saniye sürer; stok veya v1 22 yuvalı kurulumlardan sorunsuz yükseltir).
  3. Özgün dosyanızı `data\ttdb\ui\ttdb_ui.ttpf.bbc-orig` olarak yedekler, **yalnızca** kullanılmayan 52 yuvayı yamalar (50 kullanılmayan koleksiyon kartı arka yüzü yuvası + `APP_ICON_CRYPTO` + `APP_ICON_GROUP_MESSENGER`) ve yamalanmış çıktıyı doğrular. İstediğiniz an **Restore** ile %100 stok duruma dönebilirsiniz.
- *Bu yama olmadan da Pester ve Fappages çökmeden çalışır, ancak stok yer tutucu kart arka yüzlerini ve kullanılmayan stok uygulama simgelerini gösterir.*

### 2. Mandy Tam Vücut Kurulumu (Areolalar + Meme Uçları + Ten Rengine Eşlenmiş Vajina — HEM VISF HEM DE VICBBE İçin Gereklidir)
1. **Ten Rengine Eşlenmiş Vajina ve Meme Uçları (HEM VISF HEM DE VICBBE'de Otomatik — Ek Adım Gerekmez):**
   - Hem **VISF** hem de **VICBBE** bağımsız sürümleri, Mandy'nin ten rengine tam eşlenen **`fr1` vajinasını (`0x1EE1_EFB2`, alt gövde diffuse `0x02c1b0930d8c1f3f`, Mandy'nin `bodylowers` dokusuyla bayt bayt aynı)** ve **Mandy tonundaki meme uçlarını (`0x768F_20FB`)** çalışma zamanında otomatik olarak akıtır, beyaz listeye alır ve giydirir.
2. **Uyumlu Gül-Bronz Göğüs Areolaları (Tek Tık Yama Aracı — HEM VISF HEM DE VICBBE İçin Bir Kez Gereklidir):**
   - Stok oyun, Mandy'nin göğüs diffuse dokusunu (`data\ttdb\peds\ttdb_peds_1_3.ttpf` içindeki `#988`) göğüs bölgesinde pürüzsüz ve boyanmamış cilt olarak sunar.
   - **`Mandy-Areola-Patcher.exe`** dosyasını (**[Releases](../../releases)** sayfasından) çalıştırın **veya** **BBC Mod Manager** içindeki VISF sekmesinde **Apply Mandy Areola Patch** düğmesine tıklayın (`ttdb_peds_1_3.ttpf.bbc-orig` yedeği alır, yaklaşık 2 saniye sürer, istediğiniz an tek tıkla Restore). Bir kez uygulayın; hem VISF hem de **[VICBBE](https://github.com/fxceless/VICBBE)** otomatik olarak bunu kullanır.

---

## Kurulum

### Seçenek 1: BBC Mod Manager ile (Önerilen)

1. **[fxceless/bbc-mods Releases](https://github.com/fxceless/bbc-mods/releases)** sayfasından **`BBC-Mod-Manager.exe`** dosyasını (`v0.3.16+`) indirin.
2. 1. Adımda **VODKA** veya **LARP** seçin (BBC Mod Manager ikisini de otomatik algılar ve tek tıkla geçiş yapmanızı sağlar) ve **Install**'a tıklayın. Bu işlem evrensel DLL yükleyiciyi, VISF'i ve her iki `.panim` animasyon paketini VODKA veya LARP için doğru dizin yapısına otomatik kurar.
3. **Mods** sekmesini açın → **VISF (VI Sex Framework — WIP)** → **Intimacy Framework**'ü açın, ardından aynı sekmede **Apply Pester & Fappages UI Art Patch** ve **Apply Mandy Areola Patch** düğmelerine tıklayın (Xbox oyunu klasörünüzü VODKA'da `launcher-config.json`, LARP'ta `game-dir.txt` dosyasından otomatik bulur).
4. **Play**'e tıklayın (VODKA'da `vodka-launcher.exe` dosyasını başlatmak için **Open VODKA**).

### Seçenek 2: Bağımsız Elle Kurulum (Yalnızca VISF — Başka Mod Yok)

1. **[VISF Releases](../../releases)** sayfasından **`VISF-v0.1.21-wip.zip`**, **`Pester-UI-Patcher.exe`** ve **`Mandy-Areola-Patcher.exe`** dosyalarını indirin.
2. **`VISF-v0.1.21-wip.zip`** dosyasını uyumluluk katmanı klasörünüze çıkarın:
   - **VODKA (düz yapı):** `xinput1_4.dll` ve `bbc_mods.dll` dosyalarını VODKA kök klasörünüzde `vodka.exe` dosyasının yanına koyun ve `mods\intimacy\packs\...` klasörünü VODKA kök klasöründe tutun (veya otomatik kurulum için **BBC Mod Manager**'ı kullanın).
   - **LARP:** Doğrudan LARP kök klasörünüze çıkarın (`bin\xinput1_4.dll`, `bin\bbc_mods.dll`, `mods\intimacy\packs\...`; `bin\larp.exe` dosyasının yerine asla geçmez).
3. **`Pester-UI-Patcher.exe`** dosyasını bir kez çalıştırın (Pester'ın 50 yapay zekâ portresi ve özel Pester ile Fappages telefon simgeleri için) ve **`Mandy-Areola-Patcher.exe`** dosyasını bir kez çalıştırın (Mandy'nin uyumlu göğüs areolaları için).
4. Xbox oyununu başlatın, **Duraklatma Menüsü → Mod Settings → Intimacy** bölümünü açın ve **Intimacy Framework**'ü AÇIK konuma getirin (ya da `mods.ini` içinde `intimacy.enabled=1` yazın).

---

## Oyun İçi Kontroller (`intimacy-keys.ini`, Duraklatma Menüsü ve BBC Mod Manager ile Tamamen Özelleştirilebilir)

| Eylem | Klavye | Kontrolcü |
| --- | --- | --- |
| Jack of Hearts Striptiz Kulübü Vardiyası (Mesaiye Giriş / Sahne Direği / Özel Dans / VIP Kabin) | Yerel `CUiPrompt` (`E` / `G` / `B`) ve Seçim Penceresi | Yerel `CUiPrompt` (`Y` / `X` / `B`) ve Seçim Penceresi |
| Lucia Sokak Twerk'ü ve Müşteri Çağırma (Herhangi Bir Açık Hava Sokağı) | `T` *(Lucia/Mandy/Vicki olarak açık havada yaya, Shift/Ctrl/Alt basılı değil, aktif yoldaş yok)* | `LB + D-Pad Down` *(ikisini birden kullanıyorsanız VI OBody'yi yeniden atayın)* |
| Striptiz Direği / Sokak Müşterisi İstemleri | Yerel `CUiPrompt` (`E` / `G` / `B`) | Yerel `CUiPrompt` (`Y` / `X` / `B`) |
| Pester / Fappages / WhatUp! Aç | Telefon kontrolleri (`Up` → kutucuğu seç) | Telefon kontrolleri (`D-Pad Up` → kutucuğu seç) |
| Pester Kaydırma (Beğen / Beğenme / Geri) | Yerel ekran kısayolları (`Enter` / `Backspace` / oklar) | Yerel ekran düğmeleri (`A` / `X` / `B`) |
| Güvenli Evde / Crib Mobilyasında / Halka Açık Duvarda Partnerle Başla | İstem tuşu (`controls.ini`'ye göre `E` / `F`) | `Y` (partnerin/mobilyanın/duvarın yanında yayayken) |
| Park Halindeki Araba — Ön Koltuk / Kaput / Bagaj / Kamyonet Kasası / Yan | İstem tuşu (`controls.ini`'ye göre `G` / `B`) | `X` (park halindeki arabanın içinde veya dış yanında) |
| Park Halindeki Araba — Arka Koltuk / Açık Kamyonet Kasası | İstem tuşu (`controls.ini`'ye göre `R` / `B`) | `B` (park halindeki arabanın içinde; `Y` çıkış için serbest kalır) |
| Partneri Eve Gönder | İstem tuşu (`controls.ini`'ye göre `G` / `B`) | `X` (güvenli evde mobilyadan uzakta yayayken) |
| *Pipework* Lavabosundan Sonra Mandy'yi Kabul Et | Yerel Seçim Penceresi / `F7` | Yerel Seçim Penceresi |
| Hızlı Tekrar Tetikleyici (yakındaki partner/NPC) | `F8` | `LB + D-Pad Up` |
| Sonraki / Önceki Animasyon Aşaması | `]` / `[` veya `PgUp` / `PgDn` | `LB + D-Pad Right / Left` |
| Sonraki / Önceki Tüm Animasyon Paketi | `\` veya `Insert` (Sonraki) / `Delete` (Önceki) | `LB + X` / `L1 + Square` (Sonraki), `LB + A` / `L1 + Cross` (Önceki) |
| Hızlandır / Yavaşlat | `+` / `-` | `LB + D-Pad Up / Down` |
| Sahne Kamerasını Değiştir (Yörünge / POV / Yakın Çekim) | `F6` | `LB + RB` |
| Yörünge Kamerası Eğim / Yön / Yakınlaştırma | Fare veya `I/J/K/L` + `O/P` | Sağ Çubuk + `LT`/`RT` |
| Tüm Sahneyi Taşı / Yükselt / Döndür | `Numpad 4/6/8/2/7/9`, `/`/`*` (`Numpad 0` hedef, `5` sıfırla) | `RB` basılı + Sol Çubuk (taşı), `RB` + Sağ Çubuk/D-Pad (yükseklik ve döndürme), `RB` + `L3`/`R3` (sıfırla) |
| Soyunma Seviyesini Değiştir | `F9` | `LB + Y` |
| Ereksiyon Açısını Ayarla | `Numpad 1/3` | — |
| Sahne Durum Bildirimlerini Gizle | **Mod Settings → Intimacy → Scene Status Notifications** | **Mod Settings → Intimacy → Scene Status Notifications** |
| Sahneyi Temiz Biçimde Bitir | `Backspace` (VODKA'da önerilir) veya `F10` | `LB + B` |

> **VODKA notu:** VODKA, `F7` (Birinci Şahıs) ve `F10` (Overlay) tuşlarını yerel olarak kullanır. Sahneleri başlatmak için yerel oyun içi istemi/pencereyi, VODKA'da temiz çıkış için ise **`Backspace`** (veya kontrolcüde **`LB + B`**) kullanın.
>
> **Sokak Müşteri Çağırma notu:** Sokak Twerk'ü ve Müşteri Çağırma, **Leonida'daki herhangi bir açık hava sokağında** çalışır (tek bir sokakla sınırlı değildir). Açık havada yaya olarak yol trafiğinin veya park halindeki bir arabanın yakınında (`~10–48 m`) durun, aktif yoldaşınız olmasın ve **`T`** (klavye, `Shift`/`Ctrl`/`Alt` basılı tutmadan) ya da **`LB + D-Pad Down`** (kontrolcü) tuşlarına basın. `EMOTES` çarkını kullanmak yalnızca tek kişilik animasyonlar oynatır ve sokak müşterilerini çekmez.

---

## Dürüst Sınırlamalar (Mevcut WIP Sürümü)

- **Animasyonlarda çakışma ve el yerleşimi iyileştirmesi sürüyor:** `v0.1.16-wip`, `mandy_bedroom_core` paketini (ve 14 paketin tamamında ilk yumuşak anahtar kare geçişini) önemli ölçüde iyileştirmiştir, **ancak tüm animasyon paketleri veya çakışma/el yanlış yerleşimi sorunları henüz giderilmemiştir**. Kalan paketlerin birçoğu (yatak, koltuk, sandalye, masa, araba, duvar ve Lucia paketleri) aşama aşama ayrı ayrı cilalanmamıştır ve gelecek güncellemelerde ele alınacaktır.

- **Özel Pester fotoğrafları ve telefon simgeleri için tek seferlik Arayüz Görseli Yaması gerekir:** VISF telif hakkı bulunan oyun arşivlerini asla dağıtmadığından, yerel `data\ttdb\ui\ttdb_ui.ttpf` dosyanızı yamalamak için **`Pester-UI-Patcher.exe`** dosyasını bir kez çalıştırmanız (veya BBC Mod Manager'da **Apply Pester & Fappages UI Art Patch** düğmesine tıklamanız) gerekir. Bu olmadan iki uygulama da çökmeden işlevsel olarak çalışır, ancak 20 yapay zekâ portresi ve özel simgeler yerine stok kullanılmayan simgeleri ve stok kart arka yüzü yer tutucularını gösterir.
- **Serbest dolaşımda Jason ve Lucia (görevler sırasında gizli):** Pester, Fappages ve Kişiler/WhatUp! yoldaşları, serbest dolaşımda Jason (kadınlar) ile Lucia (erkekler) arasında listelerini otomatik değiştirir ve aktif görevler sırasında gizli kalır. Lucia'nın Erkek Sürümü Fappages/Pester'ı şu an oyunun yerleşik kişi/arayüz portre yuvalarını yeniden kullanırken, Jason'ın 20 Pester portresi `Pester-UI-Patcher.exe` kullanır.
- **Pester eşleşmeleri için kayıt dosyasında kalıcılık yok:** Eşleşme geçmişi ve kaydırma destesi konumu, VISF kayıt dosyalarınızı asla değiştirmemek veya bozma riskine sokmamak için tasarım gereği oyun yeniden başlatıldığında / kayıt yeniden yüklendiğinde sıfırlanır.
- **Paylaşılan yakınlaşma sesi ve yalnızca metinli WhatUp! planlaması:** Pester buluşmaları gerçek oyun içi Xbox oyunu 3B spor salonu/plaj ped modellerini ve kıyafetlerini, ten rengine eşlenen meme uçları, areolalar ve genital bölgeyle birlikte doğurur; sahne içi inlemeler VISF'in paylaşılan yerel VOFX ses havuzunu kullanır ve WhatUp! buluşmaları yalnızca metinli yanıtlar kullanır (özel seslendirmeli telefon görüşmesi yok).
- **Aynı anda tek aktif yoldaş:** Aynı anda yalnızca bir Pester, Fappages veya Mandy yoldaşı aktif olabilir; değiştirmek için mevcut partnerinizi eve gönderin (veya yeni bir sohbet başlatın).
- **EXTREME WIP — Lucia Sokak Eskortluğu / Striptiz Direği / Twerk:** Yeni eklenen deneysel özellik uçtan uca çalışır (direk dansı, sokak twerk'ü, müşterinin yanaşması, pazarlık, yolcu yolculuğu, ıssız yerde araba/kaput/duvar/sokak sahneleri ve gerçek Cüzdan ödemesi), ancak küçük arabalar ön koltuk pozisyonlarında hâlâ çakışabilir ve birçok animasyon halen iyileştirilmektedir. (Kontrolcüde VISF ile birlikte **VI OBody** kullanıyorsanız ikisi de varsayılan olarak `LB + D-Pad Down` kullanır; OBody'yi **Mod Settings → OBody: NPC Switcher** altından yeniden atayın.)
- **WIP çoklu mod uyumluluğu:** VISF ile birlikte başka oynanış modları çalıştırmak ara sıra çakışmalara yol açabilir; beklenmedik bir davranışla karşılaşırsanız **Duraklatma Menüsü → Mod Settings** bölümünden diğer modları devre dışı bırakın.

---

## Özel Animasyon Paketleri

Blender `.glb` veya çift animasyon paketlerini `mods/intimacy/packs/<pack_id>/` altında eklenip çıkarılabilir `.panim` dosyalarına dönüştürmek için [`tools/intimacy/README.md`](tools/intimacy/README.md) dosyasına bakın.

---

## Yol Haritası (Planlanan Gelecek Güncellemeler)

- Ek partnerler, Lucia sürümü için özel yapay zekâ Pester portreleri ve aynı cinsiyetten/genişletilmiş eşleşmeler
- Genişletilmiş telefon konuşmaları, takılma mekânları ve güvenli ev noktaları
- Daha fazla animasyon paketi, aşama ve özelleştirme seçeneği
- Daha sıkı aktif görev algılama ve diğer BBC modlarıyla uyumluluk cilası

---

## Lisans

**GPL-3.0-or-later** ile lisanslanmıştır ([`LICENSE`](LICENSE)). Telif hakkıyla korunan hiçbir oyun dosyası, doku veya çalıştırılabilir dosya içermez.
