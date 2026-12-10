# caspar-ndi: differences from the C++ client

## Loading the runtime

- **NDI works on macOS and Linux too.** The original loads the NDI Runtime on
  Windows only and logs "NDI: Only supported on Windows" everywhere else. The
  port looks in the same two places on every platform, then asks the system
  loader for the bare library name (PORTING.md, *Deliberate differences*), so
  that line is never written; a runtime that is not there logs "NDI: Failed
  to load ..." as on Windows. <!-- difference: ndi/loads-on-every-platform -->
- **"Failed to load" carries the loader's text where there is no error
  number.** The original logs `GetLastError()` ("NDI: Failed to load <path>
  (error 126)"). On Windows the port logs the same number; dlopen gives no
  number, so on macOS and Linux the brackets hold its message. <!-- difference: ndi/failed-to-load-error-text -->
