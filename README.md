# SoundLink

Rust + GPUI (`gpui-kit`) ile geliştirilmiş, **Soundpad** benzeri modern masaüstü ses tahtası (soundboard) ve sanal mikrofon yönlendirme uygulaması.

## Özellikler
- **Çift Çıkışlı Ses Motoru:** Sesleri aynı anda hem hoparlör/kulaklığınıza (Monitor) hem de sanal mikrofona (ör. VB-CABLE Input) yönlendirir.
- **Mikrofon Passthrough & Noise Gate:** Gerçek mikrofonunuzu ses tahtasıyla birleştirerek Discord, oyun içi sohbet veya OBS'e aktarır.
- **yt-dlp ile İndirmeden Canlı Oynatma:** YouTube, SoundCloud, TikTok vb. linkleri diske kaydetmeden doğrudan bellek içi PCM akışıyla oynatır.
- **İsteğe Bağlı İndirme:** Beğendiğiniz linkleri tek tıkla kütüphanenize (`OPUS`, `MP3`, `WAV`, `FLAC`) indirip çevrimdışı oynatabilirsiniz.
- **Kapsamlı Ayarlar:** Cihaz seçimi, sample rate (44.1 / 48 kHz), mikrofon kazancı, noise gate, çoklu ses (overlap), auto-ducking, global kısayollar.
- **Karanlık & Aydınlık Tema:** `gpui-kit` ile anlık tema geçişi.
- **Sorun Tespit ve Otomatik Düzeltme:** Eksik `yt-dlp`, `FFmpeg`, sanal ses kablosu ve ses akışı sorunlarını tespit eder ve tek tıkla düzeltir.

## Derleme ve Çalıştırma
```bash
cargo run --release
```

## Testler
```bash
cargo test
```
