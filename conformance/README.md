# Remuda v2 conformance corpus

This is the language-neutral, public fixture root for the Remuda v2 control protocol. Fixtures
are UTF-8 JSON with a final LF byte; when a `frame_hex_path` is present, the file contains the
exact four-byte unsigned big-endian payload length followed by those JSON bytes in lowercase hex.

The manifest pins each fixture with SHA-256. Consumers should validate the checksum before parsing,
compare typed outcomes (never evidence prose), and treat every fixture as non-secret test data.
This first BASE-03/CF-01 slice freezes Hello negotiation and a closed-schema negative only; the
scenario driver and lifecycle corpus are not yet published.
