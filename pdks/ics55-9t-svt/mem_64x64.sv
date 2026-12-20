// ICS55 9T SVT structural implementation of the 64x64 2R1W GPR array (`mem_64x64`).
//
// Replaces 4,032 enabled flip-flops (`EDFFQX0P5_9TSVT`, 9.72 um^2) with
// 4,032 plain flip-flops (`DFFQX0P5_9TSVT`, 7.20 um^2) gated per entry by a
// glitch-free active-low latch (`LATNQX1_9TSVT`) and four 16-fanout clock AND
// gates (`CLKAND2X2_9TSVT`, matching `STA_MAX_FANOUT := 16` with 1-stage gate
// insertion delay). Entry 0 is hardwired to zero (`r0`).
module mem_64x64 (
  input  [5:0]  R0_addr,
  input         R0_en,
  input         R0_clk,
  output [63:0] R0_data,
  input  [5:0]  R1_addr,
  input         R1_en,
  input         R1_clk,
  output [63:0] R1_data,
  input  [5:0]  W0_addr,
  input         W0_en,
  input         W0_clk,
  input  [63:0] W0_data
);

  wire [63:0] mem [0:63];
  assign mem[0] = 64'd0;

  genvar i, g, b;
  generate
    for (i = 1; i < 64; i = i + 1) begin : gen_entry
      wire entry_wen = W0_en && (W0_addr == i[5:0]);
      wire en_lat;

      LATNQX1_9TSVT u_cg_lat (
        .CKN (W0_clk),
        .D   (entry_wen),
        .Q   (en_lat)
      );

      for (g = 0; g < 4; g = g + 1) begin : gen_grp
        wire gclk;

        CLKAND2X2_9TSVT u_cg_and (
          .A (W0_clk),
          .B (en_lat),
          .Y (gclk)
        );

        for (b = 0; b < 16; b = b + 1) begin : gen_bit
          DFFQX0P5_9TSVT u_dff (
            .CK (gclk),
            .D  (W0_data[g * 16 + b]),
            .Q  (mem[i][g * 16 + b])
          );
        end
      end
    end
  endgenerate

  reg [5:0] r0_addr_q;
  reg [5:0] r1_addr_q;

  always @(posedge R0_clk) begin
    if (R0_en) begin
      r0_addr_q <= R0_addr;
    end
  end

  always @(posedge R1_clk) begin
    if (R1_en) begin
      r1_addr_q <= R1_addr;
    end
  end

  assign R0_data = mem[r0_addr_q];
  assign R1_data = mem[r1_addr_q];
endmodule
