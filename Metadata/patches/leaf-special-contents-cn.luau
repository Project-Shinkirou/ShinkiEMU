-- Requires the separately supplied Chinese script, UI and font PAKs.
-- The official base PAKs and the translation PAKs keep their original names.
local function pinned(ctx, root, path, size, sha256)
    local input = ctx.open(root, path)
    ctx.check(path .. " size", input:size() == size, "Unsupported archive revision")
    ctx.check(path .. " SHA-256", input:sha256() == sha256, "Unsupported archive revision")
end

local translated = {"script_cn.pak", "gcn.pak", "fon.pak"}

return {
    id = "leaf-special-contents-cn",
    version = 1,
    title = "白色相簿 2 Special Contents：简体中文汉化资源适配",
    apply = function(ctx)
        pinned(ctx, "source", "script.pak", 5242793, "9b8a02b9d569bcf9f501eaf55bca5ba22be13a6f2eedbf836e3f4f6a2c8fc1a3")
        pinned(ctx, "source", "grp.pak", 113512769, "eabc97f9c2e04c6da87895e761bdd46961ff8e5665aa24f3b13cf9265768cfaa")
        pinned(ctx, "patch", "script_cn.pak", 5243108, "ff0e441e1a2c9fd6b4d7e62ccf92b474a736d1082b32f6c1c678f99af3bc635d")
        pinned(ctx, "patch", "gcn.pak", 111540235, "f2c53fb59e4bc41ee82e8925b640290b578c049f71c0adfd0fb9dec50751038f")
        pinned(ctx, "patch", "fon.pak", 6777647, "b41b93168d618917056ebff354b6e42f957c9d7a9a14f42f3f265392096169ee")

        local replaced = {}
        for _, path in ipairs(translated) do
            replaced[path] = true
        end
        -- Keep the native resources, not Windows launchers, utilities or saves.
        for _, entry in ipairs(ctx.list("source", "")) do
            local path = string.lower(entry.name)
            if entry.kind == "file" and string.sub(path, -4) == ".pak" and not replaced[path] then
                ctx.copy("source", entry.name, entry.name)
            end
        end
        for i, path in ipairs(translated) do
            ctx.copy("patch", path, path)
            ctx.progress("复制中文资源", i, #translated)
        end
        -- The native title path needs resources absent from this edition. Start
        -- at the existing scenario entry without changing the archives or EXEs.
        return {
            plugin_id = "whitealbum2-Android",
            configuration = {entry_scene = "4000", script_bank = "script_cn", graphics_bank = "gcn"},
        }
    end,
}
