# Security policy

Please report suspected vulnerabilities **privately** via GitHub's *Security → Report a vulnerability* on
<https://github.com/faridridgd/open-photosvz>. Do not open public issues for exploitable bugs.

Open PhotosVZ parses untrusted image files. Decoding is bounded (file size, dimensions, pixel count, memory, frame count)
and decoder panics are caught, but bugs in third-party decoders are possible. Keep the app updated; CI runs `cargo audit`
and `cargo deny`. Supported: the latest 1.x release.
