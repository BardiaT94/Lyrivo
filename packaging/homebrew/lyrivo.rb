cask "lyrivo" do
  version "@VERSION@"
  sha256 "@SHA256@"

  url "https://github.com/BardiaT94/Lyrivo/releases/download/v#{version}/lyrivo-macos.zip"
  name "Lyrivo"
  desc "Music player for YouTube Music with lyrics at its center"
  homepage "https://github.com/BardiaT94/Lyrivo"

  depends_on macos: :monterey

  app "Lyrivo.app"

  zap trash: [
    "~/Library/Application Support/lyrivo",
    "~/Library/Caches/lyrivo",
  ]

  caveats <<~EOS
    Lyrivo is not notarized by Apple. The first time, open it once, then go to
    System Settings > Privacy & Security and click "Open Anyway".
  EOS
end
