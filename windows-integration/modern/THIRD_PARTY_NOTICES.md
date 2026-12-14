# Rove Explorer extension notices

This DLL uses the MIT option for both Windows bindings from [Microsoft windows-rs](https://github.com/microsoft/windows-rs).
Neither the SDK test host nor a compressor ships in the DLL.

The SBOM covers the locked Cargo dependency graph. The Windows build also links the Rust standard library and the [Microsoft C runtime](https://learn.microsoft.com/en-us/windows-hardware/drivers/develop/using-the-microsoft-c-runtime-with-user-mode-drivers-and-apps) statically.
The compiler, Windows SDK and runtime retain their own terms. Rebuild after static runtime security updates.

- [windows-link 0.2.1](https://crates.io/crates/windows-link/0.2.1)
- [windows-sys 0.61.2](https://crates.io/crates/windows-sys/0.61.2)

## Microsoft MIT license

~~~text
    MIT License

    Copyright (c) Microsoft Corporation.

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
    SOFTWARE
~~~
