ALTER TABLE refunds
    ADD COLUMN IF NOT EXISTS initiated_by UUID REFERENCES users(id) ON DELETE SET NULL,
    ADD COLUMN IF NOT EXISTS restock_items BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS shipping_refund_paise BIGINT NOT NULL DEFAULT 0;

ALTER TABLE refunds
    ADD CONSTRAINT refunds_shipping_refund_chk CHECK (
        shipping_refund_paise >= 0 AND shipping_refund_paise <= amount_paise
    );

CREATE TABLE refund_line_items (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    refund_id UUID NOT NULL REFERENCES refunds(id) ON DELETE CASCADE,
    order_item_id UUID NOT NULL REFERENCES order_items(id) ON DELETE RESTRICT,
    quantity INT NOT NULL,
    restock_qty INT NOT NULL DEFAULT 0,
    taxable_paise BIGINT NOT NULL,
    cgst_paise BIGINT NOT NULL,
    sgst_paise BIGINT NOT NULL,
    igst_paise BIGINT NOT NULL,
    total_gst_paise BIGINT NOT NULL,
    amount_paise BIGINT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT refund_line_items_qty_chk CHECK (quantity > 0),
    CONSTRAINT refund_line_items_restock_chk CHECK (restock_qty >= 0 AND restock_qty <= quantity),
    CONSTRAINT refund_line_items_amounts_chk CHECK (
        taxable_paise >= 0
        AND cgst_paise >= 0
        AND sgst_paise >= 0
        AND igst_paise >= 0
        AND total_gst_paise = cgst_paise + sgst_paise + igst_paise
        AND amount_paise > 0
        AND amount_paise = taxable_paise + total_gst_paise
    )
);

CREATE UNIQUE INDEX refund_line_items_refund_item_uq
    ON refund_line_items (refund_id, order_item_id);
CREATE INDEX refund_line_items_order_item_idx
    ON refund_line_items (order_item_id);

CREATE TABLE credit_note_counters (
    fy_code TEXT PRIMARY KEY,
    last_seq INT NOT NULL DEFAULT 0,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT credit_note_counters_fy_chk CHECK (fy_code ~ '^[0-9]{4}$'),
    CONSTRAINT credit_note_counters_seq_chk CHECK (last_seq >= 0)
);

CREATE TABLE credit_notes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    order_id UUID NOT NULL REFERENCES orders(id) ON DELETE RESTRICT,
    invoice_id UUID NOT NULL REFERENCES invoices(id) ON DELETE RESTRICT,
    refund_id UUID NOT NULL REFERENCES refunds(id) ON DELETE RESTRICT,
    fy_code TEXT NOT NULL,
    seq_number INT NOT NULL,
    credit_note_number TEXT NOT NULL,
    reason TEXT NOT NULL,
    issued_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    seller_legal_name TEXT NOT NULL,
    seller_gstin TEXT,
    seller_address TEXT NOT NULL,
    seller_state_name TEXT NOT NULL,
    seller_state_code TEXT NOT NULL,
    buyer_name TEXT NOT NULL,
    delivery_address_text TEXT NOT NULL,
    place_of_supply_code TEXT NOT NULL,
    supply_type TEXT NOT NULL,
    taxable_total_paise BIGINT NOT NULL,
    cgst_paise BIGINT NOT NULL,
    sgst_paise BIGINT NOT NULL,
    igst_paise BIGINT NOT NULL,
    total_gst_paise BIGINT NOT NULL,
    grand_total_paise BIGINT NOT NULL,
    line_items_snapshot JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),

    CONSTRAINT credit_notes_fy_chk CHECK (fy_code ~ '^[0-9]{4}$'),
    CONSTRAINT credit_notes_seq_positive_chk CHECK (seq_number > 0),
    CONSTRAINT credit_notes_number_len_chk CHECK (
        char_length(credit_note_number) BETWEEN 1 AND 16
        AND BTRIM(credit_note_number) = credit_note_number
    ),
    CONSTRAINT credit_notes_totals_chk CHECK (
        taxable_total_paise >= 0
        AND cgst_paise >= 0
        AND sgst_paise >= 0
        AND igst_paise >= 0
        AND total_gst_paise = cgst_paise + sgst_paise + igst_paise
        AND grand_total_paise = taxable_total_paise + total_gst_paise
        AND grand_total_paise > 0
    )
);

CREATE UNIQUE INDEX credit_notes_refund_id_uq ON credit_notes (refund_id);
CREATE UNIQUE INDEX credit_notes_fy_seq_uq ON credit_notes (fy_code, seq_number);
CREATE UNIQUE INDEX credit_notes_number_uq ON credit_notes (credit_note_number);
CREATE INDEX credit_notes_order_idx ON credit_notes (order_id, created_at ASC);

ALTER TABLE webhook_events
    ADD COLUMN IF NOT EXISTS attempts INT NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS last_attempt_at TIMESTAMPTZ;

CREATE INDEX IF NOT EXISTS webhook_events_attention_idx
    ON webhook_events (received_at DESC)
    WHERE status IN ('failed', 'queued');
