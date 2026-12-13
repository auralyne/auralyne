// Display-name cleanup for GGUF filenames: keeps the useful part of the name
// (family, size, variant) and drops quantization/vendor suffixes such as
// -Q4_K_M, _IQ4_XS, -UD or -GGUF.

export function formatModelDisplayName(filename) {
    let name = String(filename || '').replace(/\.gguf$/i, '');
    let prev;
    do {
        prev = name;
        name = name
            .replace(/[-_](?:Q\d+_[A-Z0-9_]+|IQ\d+_[A-Z0-9]+|F16|BF16|F32|MXFP4)$/i, '')
            .replace(/[-_](?:UD|GGUF|it)$/i, '');
    } while (name !== prev);
    return name.replace(/[-_]+/g, ' ').replace(/\s+/g, ' ').trim();
}
