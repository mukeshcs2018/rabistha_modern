INSERT INTO categories (slug, name, description, sort_order, is_active) VALUES
    ('co-ord-sets', 'Co-ord Sets', 'Handcrafted linen and pure cotton co-ord sets with tonal embroidery.', 10, TRUE),
    ('suits', 'Suits', 'Breathable cotton and handloom ethnic suits crafted for everyday grace.', 20, TRUE),
    ('dresses', 'Dresses', 'Timeless woven and embroidered dresses in natural fibres.', 30, TRUE),
    ('bridal-co-ords', 'Bridal Co-ords', 'Celebratory hand-embroidered co-ord ensembles crafted in small batches.', 40, TRUE)
ON CONFLICT (slug) DO NOTHING;
