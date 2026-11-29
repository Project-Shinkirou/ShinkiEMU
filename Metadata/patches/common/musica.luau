-- Extract ordered display-name translations from pinned PE32 resources.
local musica = {}

local function reject(ctx, message)
    ctx.fail("UNSUPPORTED_INPUT", message)
end

local function origin_hash(raw)
    local hash = 0
    for at = 0, buffer.len(raw) - 1 do
        local byte = buffer.readu8(raw, at)
        if byte ~= 0 then
            hash = (hash * 131 + byte) % 2147483648
        end
    end
    return hash
end

-- Offline SC uses the display-name pointer, not the executable's second
-- Japanese reference pointer. Pinned Chinese archives also contain GBK targets.
function musica.names(ctx, executable, patch, layout)
    local pe = ctx.load("common/pe.luau")
    local original = pe.parse(ctx, executable)
    local translated = pe.parse(ctx, patch)
    if original.machine ~= 0x14c or translated.machine ~= 0x14c then
        reject(ctx, "Musica name table requires the supported PE32 inputs")
    end
    local names = {}
    for index, target_rva in ipairs(layout.targets) do
        ctx.check_cancelled()
        local pair = pe.offset(original, layout.table_rva + (index - 1) * 8, 8)
        local source_va = original.reader:u32le(pair)
        if source_va < original.base then
            reject(ctx, "Musica name source pointer is outside the image")
        end
        local source_offset = pe.offset(original, source_va - original.base, 1)
        local raw = original.reader:cstring(source_offset, 4097)
        pe.offset(original, source_va - original.base, buffer.len(raw) + 1)
        if buffer.len(raw) == 0 or buffer.len(raw) > 4096 then
            reject(ctx, "Musica source name is empty or oversized")
        end
        -- Validate the actual script encoding, but hash original bytes.
        ctx.encoding.decode(raw, "gbk")
        local target_offset = pe.offset(translated, target_rva, 1)
        local target = translated.reader:cstring(target_offset, 4097)
        pe.offset(translated, target_rva, buffer.len(target) + 1)
        if buffer.len(target) == 0 or buffer.len(target) > 4096 then
            reject(ctx, "Musica translated name is empty or oversized")
        end
        local text = ctx.encoding.decode(target, "gbk")
        local hash = origin_hash(raw)
        table.insert(names, { source_hash = hash, source_sha256 = ctx.hash.sha256(raw), text = text })
        local localized_sha = ctx.hash.sha256(target)
        if localized_sha ~= names[#names].source_sha256 then
            table.insert(names, { source_hash = origin_hash(target), source_sha256 = localized_sha, text = text })
        end
    end
    return {
        version = 2,
        source_encoding = "gbk",
        hash_collision_policy = "first_record",
        names = names,
        dialogue = ctx.json.decode("[]"),
    }
end

return musica
