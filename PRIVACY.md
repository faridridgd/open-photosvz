# Privacy

Open PhotosVZ is **100 % offline**.

* No telemetry, analytics, crash reporting, update checks, advertising or accounts.
* The program never opens a network connection. GPS coordinates are displayed as text; no map tiles are fetched.
* Images are decoded, edited and exported locally. Nothing is uploaded.
* The only data written is your settings file (`settings.json`: theme, language, recent files and folders, …) in
  `%APPDATA%\OpenPhotosVZ`, or `.\data` in portable mode. *Settings → Clear recent lists* and *Reset all settings* remove it.
* The only things that open a browser are links you click in the About dialog (they use your default browser).
* Exported files strip EXIF/GPS metadata by default (changeable in Settings and in the export dialog).
