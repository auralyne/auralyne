// Mixes method-only classes into a target prototype.
// Class prototype methods are non-enumerable, so Object.assign cannot copy
// them — copy property descriptors instead.
export function applyMixins(target, sources) {
    for (const source of sources) {
        for (const key of Object.getOwnPropertyNames(source.prototype)) {
            if (key === 'constructor') continue;
            Object.defineProperty(
                target.prototype,
                key,
                Object.getOwnPropertyDescriptor(source.prototype, key),
            );
        }
    }
}
