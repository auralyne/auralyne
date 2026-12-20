# Third-party licenses

Auralyne is built on top of open-source projects and assets. This file
credits every third-party component used by the application, the original
author, the source repository, the license that applies, and the
modifications Auralyne makes. Full license texts are preserved in the
"License texts" section at the end of this file.

Auralyne itself is licensed under the [MIT License](LICENSE).

---

## 1. Core runtime components

### Tauri

Auralyne's desktop shell (native window, menus, auto-updater, system
integration) is built with [Tauri](https://tauri.app).

- Original author: Tauri Programme within The Commons Conservancy
- Source: <https://github.com/tauri-apps/tauri>
- License: Apache-2.0 OR MIT
- Modifications: used as a framework; Auralyne's Rust backend and frontend
  are original code. Rust crate `tauri` / `tauri-build` and npm package
  `@tauri-apps/api` are used unmodified.

### llama.cpp

Local GGUF inference is served by `llama-server`, the HTTP backend of
[llama.cpp](https://github.com/ggml-org/llama.cpp), downloaded at runtime
as a prebuilt binary for the user's hardware (CPU / CUDA / Vulkan / Metal).

- Original author: ggml-org (Georgi Gerganov and contributors)
- Source: <https://github.com/ggml-org/llama.cpp>
- License: MIT
- Modifications: none — official release binaries are downloaded
  unmodified. Auralyne selects the right asset and manages the process.

### SQLite

Conversations, settings and workspace data are stored in SQLite, bundled
into the Rust binary via `rusqlite` (feature `bundled`).

- Original author: D. Richard Hipp / SQLite Consortium
- Source: <https://www.sqlite.org/>
- License: public domain
- Modifications: none.

### WebView2 (Windows) / WebKitGTK (Linux)

The UI renders in the platform webview provided by the OS
(Microsoft Edge WebView2 on Windows, WebKitGTK on Linux). These are
system components, not redistributed by Auralyne.

- Microsoft WebView2: proprietary, license from Microsoft
- WebKitGTK: LGPL-2.1 (system library, dynamically linked)

---

## 2. Frontend libraries (npm)

| Package | Used for | Author / source | License |
| --- | --- | --- | --- |
| [marked](https://github.com/markedjs/marked) 18.x | Markdown → HTML rendering | MarkedJS (Christopher Jeffrey) and contributors | MIT |
| [KaTeX](https://github.com/KaTeX/KaTeX) 0.19.x | Math/LaTeX rendering in messages | Khan Academy and contributors | MIT |
| [highlight.js](https://github.com/highlightjs/highlight.js) 11.x | Syntax highlighting of code blocks | Ivan Sagalaev and contributors | BSD-3-Clause |
| [PrismJS](https://github.com/PrismJS/prism) 1.x | Syntax highlighting (declared dependency) | Lea Verou and contributors | MIT |
| [@tauri-apps/api](https://github.com/tauri-apps/tauri) 1.x | Tauri IPC bridge (`invoke`) | Tauri Programme (see Tauri above) | Apache-2.0 OR MIT |

All are used unmodified via `npm` dependencies. License texts for MIT,
BSD-3-Clause and Apache-2.0 appear in the appendix.

---

## 3. Rust crates (Cargo)

Auralyne's backend depends on the following crates. All are consumed
unmodified through Cargo; transitive dependencies keep their own licenses
(see `src-tauri/Cargo.lock` for the full resolved tree).

| Crate | Role in Auralyne | Source | License |
| --- | --- | --- | --- |
| `tauri`, `tauri-build` | Desktop shell & build | <https://github.com/tauri-apps/tauri> | Apache-2.0 OR MIT |
| `serde`, `serde_json` | Serialization | <https://github.com/serde-rs/serde> | MIT OR Apache-2.0 |
| `tokio` | Async runtime | <https://github.com/tokio-rs/tokio> | MIT |
| `rusqlite` | SQLite bindings (bundled SQLite) | <https://github.com/rusqlite/rusqlite> | MIT |
| `chrono`, `iana-time-zone`, `time` | Dates & time zones | <https://github.com/chronotope/chrono>, <https://github.com/strawlab/iana-time-zone>, <https://github.com/time-rs/time> | MIT OR Apache-2.0 |
| `anyhow` | Error handling | <https://github.com/dtolnay/anyhow> | MIT OR Apache-2.0 |
| `reqwest` | HTTP client | <https://github.com/seanmonstar/reqwest> | MIT OR Apache-2.0 |
| `futures-util`, `bytes` | Async primitives | <https://github.com/rust-lang/futures-rs>, <https://github.com/tokio-rs/bytes> | MIT OR Apache-2.0 / MIT |
| `uuid` | Identifiers | <https://github.com/uuid-rs/uuid> | Apache-2.0 OR MIT |
| `sha2` | Hashing / checksums | <https://github.com/RustCrypto/hashes> | MIT OR Apache-2.0 |
| `base64` | Encoding | <https://github.com/marshallpierce/rust-base64> | MIT OR Apache-2.0 |
| `aes-gcm` | At-rest secret encryption | <https://github.com/RustCrypto/AEADs> | Apache-2.0 OR MIT |
| `rand` | Randomness | <https://github.com/rust-random/rand> | MIT OR Apache-2.0 |
| `pdf-extract` | PDF text extraction | <https://github.com/jrmuizel/pdf-extract> | MIT |
| `tracing`, `tracing-subscriber`, `tracing-appender` | Structured logging | <https://github.com/tokio-rs/tracing> | MIT |
| `sysinfo`, `num_cpus` | Hardware detection | <https://github.com/GuillaumeGomez/sysinfo>, <https://github.com/seanmonstar/num_cpus> | MIT / MIT OR Apache-2.0 |
| `dirs` | Platform directories | <https://codeberg.org/dirs/dirs-rs> | MIT OR Apache-2.0 |
| `url`, `urlencoding`, `regex` | URL & text handling | <https://github.com/servo/rust-url>, <https://github.com/kornelski/rust_urlencoding>, <https://github.com/rust-lang/regex> | MIT OR Apache-2.0 / MIT / MIT OR Apache-2.0 |
| `zip`, `tar`, `flate2`, `xz2` | Archive handling & decompression | <https://github.com/zip-rs/zip2>, <https://github.com/composefs/tar-rs>, <https://github.com/rust-lang/flate2-rs>, <https://github.com/alexcrichton/xz2-rs> | MIT / MIT OR Apache-2.0 |
| `calamine` | Spreadsheet (XLS/XLSX) reading | <https://github.com/tafia/calamine> | MIT |
| `mail-parser` | EML parsing | <https://github.com/stalwartlabs/mail-parser> | Apache-2.0 OR MIT |
| `screenshots` | Screen capture | <https://github.com/nashaofu/screenshots-rs> | Apache-2.0 |
| `image` | Image decoding | <https://github.com/image-rs/image> | MIT OR Apache-2.0 |
| `windows` | Win32 API bindings | <https://github.com/microsoft/windows-rs> | MIT OR Apache-2.0 |
| `keyring` | OS credential store | <https://github.com/open-source-cooperative/keyring-rs> | MIT OR Apache-2.0 |

For dual-licensed crates (`MIT OR Apache-2.0`), Auralyne uses them under
the MIT license; the Apache-2.0 text is reproduced in the appendix for
completeness.

---

## 4. Fonts and icons

### Space Grotesk (font)

Used for the UI typeface, bundled as `src/assets/fonts/space-grotesk-var.woff2`.

- Original author: Florian Karsten — The Space Grotesk Project Authors
- Source: <https://github.com/floriankarsten/space-grotesk>
  (also distributed via Google Fonts)
- License: SIL Open Font License 1.1 (OFL-1.1)
- Modifications: variable font file used unmodified.

### Simple Icons

Marketplace and MCP connector logos are served from
`cdn.simpleicons.org` and local SVG copies under
`src/assets/marketplace/icons/`.

- Original author: Simple Icons contributors
- Source: <https://github.com/simple-icons/simple-icons>
- License: CC0-1.0 (public domain dedication)
- Modifications: icons used unmodified; brand names/trademarks remain
  the property of their respective owners.

---

## 5. Adapted source code

### Pixel wildlife engine (Ascii Animals)

Auralyne's ambient pixel-art animal layer (butterflies, koi, jellyfish,
dragonflies, frogs, cranes, crabs — `src/decor/PixelWildlife.js` and
`src/decor/wildlife/`) is **adapted from** the "ASCII Animals New Tab"
browser extension. The animal sprites, palettes, motion personalities,
trails, food/ripple effects and interaction model are ported from its
`newtab.js` canvas engine; Auralyne adds species selection, accent-color
theming, chat-zone ghosting, population scaling and Tauri integration.

- Original author: Pawan-webdeveloper
- Source: <https://github.com/Pawan-webdeveloper/Ascii-Animals-extension>
- License: MIT
- Copyright: Copyright (c) 2026 Pawan-webdeveloper
- Modifications: adapted and integrated into the Auralyne user interface;
  the original MIT license is preserved below.

```
MIT License

Copyright (c) 2026 Pawan-webdeveloper

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

---

## 6. Optional components installed at runtime

These are **not bundled** with Auralyne — the app downloads or launches
them only when the user installs the corresponding extension. They keep
their own licenses.

### REA — Reverse Engineer Anything (pack)

The `rea` marketplace pack wraps the REA toolkit: an MCP server plus a
bundled skill. On first use Auralyne's runtime auto-provisions a
standalone Node.js, the `rea-agents` npm package, a 64-bit JDK and
Ghidra (~1.1 GB, one-time).

- Original author: morluto (REA project)
- Source: <https://github.com/morluto/rea> · <https://rea.tools> ·
  npm `rea-agents`
- License: MIT
- Packaged by: Auralyne (`release/content/mcps/packs/rea/`)
- Auto-provisioned toolchain: Node.js (MIT, OpenJS Foundation),
  Eclipse Ghidra (Apache-2.0, NSA), a 64-bit JDK (GPL-2.0 with the
  Classpath Exception, OpenJDK community)

### MCP servers referenced by the official catalog

- `@modelcontextprotocol/server-memory` — persistent knowledge graph.
  Source: <https://github.com/modelcontextprotocol/servers>.
  License: MIT/Apache-2.0 (project in MIT→Apache-2.0 transition;
  see the package LICENSE).
- `@modelcontextprotocol/server-puppeteer` — browser automation.
  Source: <https://github.com/modelcontextprotocol/servers>.
  License: MIT.
- `blender-mcp` — Blender integration.
  Source: <https://github.com/ahujasid/blender-mcp>.
  License: MIT.

Remote MCP connectors (GitHub, Google Drive/Gmail/Calendar, Notion,
Dropbox, Canva, Figma Dev Mode) are **hosted services** operated by
their respective vendors — no code is redistributed by Auralyne.

---

## 7. Build-time only dependencies

Used to develop/build Auralyne but not shipped to end users:

| Package | Author / source | License |
| --- | --- | --- |
| [Vite](https://github.com/vitejs/vite) 6.x | VoidZero / vitejs contributors | MIT |
| [Playwright](https://github.com/microsoft/playwright) (`playwright-core`) | Microsoft | Apache-2.0 |
| [sharp](https://github.com/lovell/sharp) | Lovell Fuller and contributors | Apache-2.0 |
| [pngjs](https://github.com/pngjs/pngjs) | PNGJS contributors | MIT |
| [@tauri-apps/cli](https://github.com/tauri-apps/tauri) 1.x | Tauri Programme | Apache-2.0 OR MIT |

---

## License texts

The full texts of the licenses referenced above are reproduced below.
Where several projects share a license, the text appears once.

### MIT License

Applies to: marked, KaTeX, PrismJS, `tokio`, `rusqlite`, `bytes`,
`pdf-extract`, `tracing*`, `sysinfo`, `urlencoding`, `zip`, `calamine`,
`image` (option), `pngjs`, Vite, REA/`rea-agents`, `blender-mcp`,
`@modelcontextprotocol/server-puppeteer`, llama.cpp, Node.js
(copyright "Node.js contributors", OpenJS Foundation), and all
`MIT OR Apache-2.0` crates used under the MIT option.

```
MIT License

Copyright (c) <year> <copyright holders>

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### Apache License 2.0

Applies to: Tauri, `screenshots`, Playwright, sharp, `@tauri-apps/api`,
`@tauri-apps/cli`, Ghidra, WebKitGTK-related notices, and all
`Apache-2.0 OR MIT` crates used under the Apache option.

```
                                 Apache License
                           Version 2.0, January 2004
                        http://www.apache.org/licenses/

   TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

   1. Definitions.

      "License" shall mean the terms and conditions for use, reproduction,
      and distribution as defined by Sections 1 through 9 of this document.

      "Licensor" shall mean the copyright owner or entity authorized by
      the copyright owner that is granting the License.

      "Legal Entity" shall mean the union of the acting entity and all
      other entities that control, are controlled by, or are under common
      control with that entity. For the purposes of this definition,
      "control" means (i) the power, direct or indirect, to cause the
      direction or management of such entity, whether by contract or
      otherwise, or (ii) ownership of fifty percent (50%) or more of the
      outstanding shares, or (iii) beneficial ownership of such entity.

      "You" (or "Your") shall mean an individual or Legal Entity
      exercising permissions granted by this License.

      "Source" form shall mean the preferred form for making modifications,
      including but not limited to software source code, documentation
      source, and configuration files.

      "Object" form shall mean any form resulting from mechanical
      transformation or translation of a Source form, including but
      not limited to compiled object code, generated documentation,
      and conversions to other media types.

      "Work" shall mean the work of authorship, whether in Source or
      Object form, made available under the License, as indicated by a
      copyright notice that is included in or attached to the work
      (an example is provided in the Appendix below).

      "Derivative Works" shall mean any work, whether in Source or Object
      form, that is based on (or derived from) the Work and for which the
      editorial revisions, annotations, elaborations, or other modifications
      represent, as a whole, an original work of authorship. For the purposes
      of this License, Derivative Works shall not include works that remain
      separable from, or merely link (or bind by name) to the interfaces of,
      the Work and Derivative Works thereof.

      "Contribution" shall mean any work of authorship, including
      the original version of the Work and any modifications or additions
      to that Work or Derivative Works thereof, that is intentionally
      submitted to Licensor for inclusion in the Work by the copyright owner
      or by an individual or Legal Entity authorized to submit on behalf of
      the copyright owner. For the purposes of this definition, "submitted"
      means any form of electronic, verbal, or written communication sent
      to the Licensor or its representatives, including but not limited to
      communication on electronic mailing lists, source code control systems,
      and issue tracking systems that are managed by, or on behalf of, the
      Licensor for the purpose of discussing and improving the Work, but
      excluding communication that is conspicuously marked or otherwise
      designated in writing by the copyright owner as "Not a Contribution."

      "Contributor" shall mean Licensor and any individual or Legal Entity
      on behalf of whom a Contribution has been received by Licensor and
      subsequently incorporated within the Work.

   2. Grant of Copyright License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      copyright license to reproduce, prepare Derivative Works of,
      publicly display, publicly perform, sublicense, and distribute the
      Work and such Derivative Works in Source or Object form.

   3. Grant of Patent License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      (except as stated in this section) patent license to make, have made,
      use, offer to sell, sell, import, and otherwise transfer the Work,
      where such license applies only to those patent claims licensable
      by such Contributor that are necessarily infringed by their
      Contribution(s) alone or by combination of their Contribution(s)
      with the Work to which such Contribution(s) was submitted. If You
      institute patent litigation against any entity (including a
      cross-claim or counterclaim in a lawsuit) alleging that the Work
      or a Contribution incorporated within the Work constitutes direct
      or contributory patent infringement, then any patent licenses
      granted to You under this License for that Work shall terminate
      as of the date such litigation is filed.

   4. Redistribution. You may reproduce and distribute copies of the
      Work or Derivative Works thereof in any medium, with or without
      modifications, and in Source or Object form, provided that You
      meet the following conditions:

      (a) You must give any other recipients of the Work or
          Derivative Works a copy of this License; and

      (b) You must cause any modified files to carry prominent notices
          stating that You changed the files; and

      (c) You must retain, in the Source form of any Derivative Works
          that You distribute, all copyright, patent, trademark, and
          attribution notices from the Source form of the Work,
          excluding those notices that do not pertain to any part of
          the Derivative Works; and

      (d) If the Work includes a "NOTICE" text file as part of its
          distribution, then any Derivative Works that You distribute must
          include a readable copy of the attribution notices contained
          within such NOTICE file, excluding those notices that do not
          pertain to any part of the Derivative Works, in at least one
          of the following places: within a NOTICE text file distributed
          as part of the Derivative Works; within the Source form or
          documentation, if provided along with the Derivative Works; or,
          within a display generated by the Derivative Works, if and
          wherever such third-party notices normally appear. The contents
          of the NOTICE file are for informational purposes only and
          do not modify the License. You may add Your own attribution
          notices within Derivative Works that You distribute, alongside
          or as an addendum to the NOTICE text from the Work, provided
          that such additional attribution notices cannot be construed
          as modifying the License.

      You may add Your own copyright statement to Your modifications and
      may provide additional or different license terms and conditions
      for use, reproduction, or distribution of Your modifications, or
      for any such Derivative Works as a whole, provided Your use,
      reproduction, and distribution of the Work otherwise complies with
      the conditions stated in this License.

   5. Submission of Contributions. Unless You explicitly state otherwise,
      any Contribution intentionally submitted for inclusion in the Work
      by You to the Licensor shall be under the terms and conditions of
      this License, without any additional terms or conditions.
      Notwithstanding the above, nothing herein shall supersede or modify
      the terms of any separate license agreement you may have executed
      with Licensor regarding such Contributions.

   6. Trademarks. This License does not grant permission to use the trade
      names, trademarks, service marks, or product names of the Licensor,
      except as required for reasonable and customary use in describing the
      origin of the Work and reproducing the content of the NOTICE file.

   7. Disclaimer of Warranty. Unless required by applicable law or
      agreed to in writing, Licensor provides the Work (and each
      Contributor provides its Contributions) on an "AS IS" BASIS,
      WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or
      implied, including, without limitation, any warranties or conditions
      of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A
      PARTICULAR PURPOSE. You are solely responsible for determining the
      appropriateness of using or redistributing the Work and assume any
      risks associated with Your exercise of permissions under this License.

   8. Limitation of Liability. In no event and under no legal theory,
      whether in tort (including negligence), contract, or otherwise,
      unless required by applicable law (such as deliberate and grossly
      negligent acts) or agreed to in writing, shall any Contributor be
      liable to You for damages, including any direct, indirect, special,
      incidental, or consequential damages of any character arising as a
      result of this License or out of the use or inability to use the
      Work (including but not limited to damages for loss of goodwill,
      work stoppage, computer failure or malfunction, or any and all
      other commercial damages or losses), even if such Contributor
      has been advised of the possibility of such damages.

   9. Accepting Warranty or Additional Liability. While redistributing
      the Work or Derivative Works thereof, You may choose to offer,
      and charge a fee for, acceptance of support, warranty, indemnity,
      or other liability obligations and/or rights consistent with this
      License. However, in accepting such obligations, You may act only
      on Your own behalf and on Your sole responsibility, not on behalf
      of any other Contributor, and only if You agree to indemnify,
      defend, and hold each Contributor harmless for any liability
      incurred by, or claims asserted against, such Contributor by reason
      of your accepting any such warranty or additional liability.

   END OF TERMS AND CONDITIONS
```

### BSD 3-Clause License

Applies to: highlight.js (Copyright (c) 2006, Ivan Sagalaev and
contributors).

```
BSD 3-Clause License

Copyright (c) <year> <copyright holder>.
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

* Redistributions of source code must retain the above copyright notice, this
  list of conditions and the following disclaimer.

* Redistributions in binary form must reproduce the above copyright notice,
  this list of conditions and the following disclaimer in the documentation
  and/or other materials provided with the distribution.

* Neither the name of the copyright holder nor the names of its
  contributors may be used to endorse or promote products derived from
  this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### SIL Open Font License 1.1 (OFL-1.1)

Applies to: Space Grotesk.

```
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded,
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting — in part or in whole — any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.
```

### Creative Commons Zero 1.0 Universal (CC0-1.0)

Applies to: Simple Icons.

```
Creative Commons Legal Code

CC0 1.0 Universal

    CREATIVE COMMONS CORPORATION IS NOT A LAW FIRM AND DOES NOT PROVIDE
    LEGAL SERVICES. DISTRIBUTION OF THIS DOCUMENT DOES NOT CREATE AN
    ATTORNEY-CLIENT RELATIONSHIP. CREATIVE COMMONS PROVIDES THIS
    INFORMATION ON AN "AS-IS" BASIS. CREATIVE COMMONS MAKES NO WARRANTIES
    REGARDING THE USE OF THIS DOCUMENT OR THE INFORMATION OR WORKS
    PROVIDED HEREUNDER, AND DISCLAIMS LIABILITY FOR DAMAGES RESULTING FROM
    THE USE OF THIS DOCUMENT OR THE INFORMATION OR WORKS PROVIDED
    HEREUNDER.

Statement of Purpose

The laws of most jurisdictions throughout the world automatically confer
exclusive Copyright and Related Rights (defined below) upon the creator
and subsequent owner(s) (each and all, an "owner") of an original work of
authorship and/or a database (each, a "Work").

Certain owners wish to permanently relinquish those rights to a Work for
the purpose of contributing to a commons of creative, cultural and
scientific works ("Commons") that the public can reliably and without fear
of later claims of infringement build upon, modify, incorporate in other
works, reuse and redistribute as freely as possible in any form whatsoever
and for any purposes, including without limitation commercial purposes.
These owners may contribute to the Commons to promote the ideal of a free
culture and the further production of creative, cultural and scientific
works, or to gain reputation or greater distribution for their Work in
part through the use and efforts of others.

For these and/or other purposes and motivations, and without any
expectation of additional consideration or compensation, the person
associating CC0 with a Work (the "Affirmer"), to the extent that he or she
is an owner of Copyright and Related Rights in the Work, voluntarily
elects to apply CC0 to the Work and publicly distribute the Work under its
terms, with knowledge of his or her Copyright and Related Rights in the
Work and the meaning and intended legal effect of CC0 on those rights.

1. Copyright and Related Rights. A Work made available under CC0 may be
protected by copyright and related or neighboring rights ("Copyright and
Related Rights"). Copyright and Related Rights include, but are not
limited to, the following:

  i. the right to reproduce, adapt, distribute, perform, display,
     communicate, and translate a Work;
 ii. moral rights retained by the original author(s) and/or performer(s);
iii. publicity and privacy rights pertaining to a person's image or
     likeness depicted in a Work;
 iv. rights protecting against unfair competition in regards to a Work,
     subject to the limitations in paragraph 4(a), below;
  v. rights protecting the extraction, dissemination, use and reuse of data
     in a Work;
 vi. database rights (such as those arising under Directive 96/9/EC of the
     European Parliament and of the Council of 11 March 1996 on the legal
     protection of databases, and under any national implementation
     thereof, including any amended or successor version of such
     directive); and
vii. other similar, equivalent or corresponding rights throughout the
     world based on applicable law or treaty, and any national
     implementations thereof.

2. Waiver. To the greatest extent permitted by, but not in contravention
of, applicable law, Affirmer hereby overtly, fully, permanently,
irrevocably and unconditionally waives, abandons, and surrenders all of
Affirmer's Copyright and Related Rights and associated claims and causes
of action, whether now known or unknown (including existing as well as
future claims and causes of action), in the Work (i) in all territories
worldwide, (ii) for the maximum duration provided by applicable law or
treaty (including future time extensions), (iii) in any current or future
medium and for any number of copies, and (iv) for any purpose whatsoever,
including without limitation commercial, advertising or promotional
purposes (the "Waiver"). Affirmer makes the Waiver for the benefit of each
member of the public at large and to the detriment of Affirmer's heirs and
successors, fully intending that such Waiver shall not be subject to
revocation, rescission, cancellation, termination, or any other legal or
equitable action to disrupt the quiet enjoyment of the Work by the public
as contemplated by Affirmer's express Statement of Purpose.

3. Public License Fallback. Should any part of the Waiver for any reason
be judged legally invalid or ineffective under applicable law, then the
Waiver shall be preserved to the maximum extent permitted taking into
account Affirmer's express Statement of Purpose. In addition, to the
extent the Waiver is so judged Affirmer hereby grants to each affected
person a royalty-free, non transferable, non sublicensable, non exclusive,
irrevocable and unconditional license to exercise Affirmer's Copyright and
Related Rights in the Work (i) in all territories worldwide, (ii) for the
maximum duration provided by applicable law or treaty (including future
time extensions), (iii) in any current or future medium and for any number
of copies, and (iv) for any purpose whatsoever, including without
limitation commercial, advertising or promotional purposes (the
"License"). The License shall be deemed effective as of the date CC0 was
applied by Affirmer to the Work. Should any part of the License for any
reason be judged legally invalid or ineffective under applicable law, such
partial invalidity or ineffectiveness shall not invalidate the remainder
of the License, and in such case Affirmer hereby affirms that he or she
will not (i) exercise any of his or her remaining Copyright and Related
Rights in the Work or (ii) assert any associated claims and causes of
action with respect to the Work, in either case contrary to Affirmer's
express Statement of Purpose.

4. Limitations and Disclaimers.

 a. No trademark or patent rights held by Affirmer are waived, abandoned,
    surrendered, licensed or otherwise affected by this document.
 b. Affirmer offers the Work as-is and makes no representations or
    warranties of any kind concerning the Work, express, implied,
    statutory or otherwise, including without limitation warranties of
    title, merchantability, fitness for a particular purpose, non
    infringement, or the absence of latent or other defects, accuracy, or
    the present or absence of errors, whether or not discoverable, all to
    the greatest extent permissible under applicable law.
 c. Affirmer disclaims responsibility for clearing rights of other persons
    that may apply to the Work or any use thereof, including without
    limitation any person's Copyright and Related Rights in the Work.
    Further, Affirmer disclaims responsibility for obtaining any necessary
    consents, permissions or other rights required for any use of the
    Work.
 d. Affirmer understands and acknowledges that Creative Commons is not a
    party to this document and has no duty or obligation with respect to
    this CC0 or use of the Work.
```

Source: <https://creativecommons.org/publicdomain/zero/1.0/legalcode.txt>.
Simple Icons dedicates its icon set to the public domain under CC0.

### Other licenses referenced

- **Public domain** — SQLite (<https://www.sqlite.org/copyright.html>).
- **GPL-2.0 with Classpath Exception** — OpenJDK/JDK builds provisioned
  by the REA pack (<https://openjdk.org/legal/>).
- **Apache-2.0** — Eclipse Ghidra, provisioned by the REA pack
  (<https://github.com/NationalSecurityAgency/ghidra>).
- **LGPL-2.1** — WebKitGTK, used as a system library on Linux
  (not redistributed).
- **Proprietary (system component)** — Microsoft Edge WebView2 Runtime
  on Windows (provided by the OS / Edge install, not redistributed).
