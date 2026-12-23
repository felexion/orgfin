// SPDX-License-Identifier: GPL-3.0-or-later
import { expect, test } from "vitest";
import { counted, fromSearch } from "./enroll";

test("the count adds up to the centavo", () => {
  expect(counted({})).toBeNull();
  expect(counted({ 100000: " " })).toBeNull();
  expect(counted({ 100000: "0" })).toBe(0);
  expect(counted({ 100000: "2", 2000: "3", 25: "3" })).toBe(206075);
});

test("a search becomes a new member", () => {
  expect(fromSearch(" 26-0001 ")).toEqual({ studentId: "26-0001", lastName: "", firstName: "" });
  expect(fromSearch("Cruz, Ana Maria")).toMatchObject({ lastName: "Cruz", firstName: "Ana Maria" });
  expect(fromSearch("Ana Maria Cruz")).toMatchObject({ lastName: "Cruz", firstName: "Ana Maria" });
  expect(fromSearch("Cruz")).toMatchObject({ lastName: "Cruz", firstName: "" });
});
